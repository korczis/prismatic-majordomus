//! A confirmed Implement is placed on this node or on a peer that asked, and a worker
//! adapter runs it within its bounds until its evidence and pushed branch (I4881).
//!
//! What these tests hold:
//! - placement's property cases (I4827's style): over any candidates and limits, the chosen
//!   candidate is never below the disk floor, under the memory gate, at the builder limit,
//!   holding a conflicting claim, absent, of another version or one that did not ask; and a
//!   refusal names the node and the limit of every candidate;
//! - the floor and the limit are read from their one source (`lib/rust_bin.sh` until I3825
//!   and I4006 move them), and changing that file changes the choice with no code change;
//! - through a running server, as the page asks it: the preview shows the token and cost
//!   bounds before anything starts; a confirmed Implement with the fixture worker adapter
//!   (test/fixtures/forge/worker.sh, never a provider) runs in the issue's worktree, ends with
//!   the issue's validation recorded as evidence and the branch pushed to the fixture forge (a
//!   local bare remote); the delivery execution opens the pull request on the fixture forge's
//!   stub API and nothing merges; a run that reaches its token bound is stopped and says which;
//! - a credential planted in the node's environment appears in no execution's input, events
//!   or answer, although the fixture worker prints it on purpose.
//!
//! They prove the criterion
//! `any-work-is-implemented-from-the-ui-through-the-mesh#the-click-is-placed-on-the-mesh`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::Fixture;
use majordomus_cli::execution::placement::{place, Candidate, Limits, Observation, Placement};
use proptest::prelude::*;
use serde_json::{json, Value};

const VERSION: &str = "1.0.0";

// ---------------------------------------------------------------- the pure function

fn candidate() -> impl Strategy<Value = Candidate> {
    (
        (
            0u8..4,
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
        (
            prop::option::of(0u64..200_000),
            prop::option::of(0u64..9),
            prop::option::of(0u64..65_536),
            any::<bool>(),
        ),
    )
        .prop_map(
            |((n, asked, live, same, conflicted), (free, builders, mem, reports))| Candidate {
                node: format!("node-{n}"),
                worker: format!("worker-{n}"),
                here: n == 0,
                asked,
                live,
                version: Some(if same { VERSION.into() } else { "0.9.0".into() }),
                conflict: conflicted.then(|| "somebody".to_string()),
                observation: reports.then_some(Observation {
                    free_mb: free,
                    builders,
                    available_mem_mb: mem,
                }),
            },
        )
}

fn limits() -> impl Strategy<Value = Limits> {
    (0u64..100_000, 0u64..8, 0u64..40).prop_map(|(floor, builders, mem)| Limits {
        min_free_mb: floor,
        min_free_mb_from: "the floor's source".into(),
        max_builders: builders,
        max_builders_from: "the limit's source".into(),
        min_available_mem_gib: mem,
        min_available_mem_gib_from: "the gate's source".into(),
    })
}

/// Whether `c` passes every bound, judged here independently of the function under test.
fn admissible(c: &Candidate, l: &Limits) -> bool {
    let Some(o) = &c.observation else {
        return false;
    };
    c.asked
        && c.live
        && c.version.as_deref() == Some(VERSION)
        && c.conflict.is_none()
        && (l.min_free_mb == 0 || o.free_mb.is_some_and(|f| f >= l.min_free_mb))
        && (l.max_builders == 0 || o.builders.is_some_and(|b| b < l.max_builders))
        && (l.min_available_mem_gib == 0
            || o.available_mem_mb
                .is_some_and(|m| m >= l.min_available_mem_gib * 1024))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn placement_never_chooses_a_candidate_without_room_and_names_every_refusal(
        candidates in prop::collection::vec(candidate(), 0..6),
        l in limits(),
    ) {
        match place(&candidates, &l, VERSION) {
            Placement::Chosen { candidate, refused } => {
                prop_assert!(admissible(&candidate, &l), "chose {candidate:?} under {l:?}");
                // the first admissible one, and every one before it refused for a reason
                let first = candidates.iter().position(|c| admissible(c, &l)).unwrap();
                prop_assert_eq!(&candidates[first], &candidate);
                prop_assert_eq!(refused.len(), first);
            }
            Placement::Refused { refused } => {
                prop_assert!(candidates.iter().all(|c| !admissible(c, &l)));
                prop_assert_eq!(refused.len(), candidates.len());
                for (r, c) in refused.iter().zip(&candidates) {
                    prop_assert_eq!(&r.node, &c.node);
                    prop_assert!(
                        r.reason.starts_with(&format!("{} is at its {}: ", c.node, r.limit)),
                        "{}", r.reason
                    );
                    let known = ["asked", "liveness", "version", "claim", "report",
                        "disk floor", "builder limit", "memory gate"];
                    prop_assert!(known.contains(&r.limit.as_str()), "{}", r.limit);
                    // a capacity refusal names the bound and where it was read
                    if ["disk floor", "builder limit", "memory gate"].contains(&r.limit.as_str()) {
                        prop_assert!(r.bound.contains("source"), "{}", r.bound);
                    }
                }
            }
        }
    }
}

#[test]
fn placement_says_which_limit_a_node_is_at() {
    let l = Limits::defaults();
    let roomy = Observation {
        free_mb: Some(100_000),
        builders: Some(0),
        available_mem_mb: Some(32_768),
    };
    let at = |o: Observation| match place(&[Candidate::here("n", "p1", VERSION, o)], &l, VERSION) {
        Placement::Refused { refused } => refused[0].reason.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        at(Observation {
            free_mb: Some(10),
            ..roomy.clone()
        }),
        "n is at its disk floor: 10 MB free against floor 5120 MB (compiled default)"
    );
    assert_eq!(
        at(Observation {
            builders: Some(5),
            ..roomy.clone()
        }),
        "n is at its builder limit: 5 builds running against limit 5 (compiled default)"
    );
    assert_eq!(
        at(Observation {
            available_mem_mb: Some(1024),
            ..roomy.clone()
        }),
        "n is at its memory gate: 1024 MB available against gate 6 GiB (compiled default)"
    );
    assert!(at(Observation {
        free_mb: None,
        ..roomy.clone()
    })
    .contains("free space unknown"));
    assert!(at(Observation {
        builders: None,
        ..roomy.clone()
    })
    .contains("builds running unknown"));
    assert!(at(Observation {
        available_mem_mb: None,
        ..roomy.clone()
    })
    .contains("available memory unknown"));
    let mut absent = Candidate::here("far", "p2", VERSION, roomy.clone());
    absent.live = false;
    let mut old = Candidate::here("old", "p3", VERSION, roomy.clone());
    old.version = None;
    let mut silent = Candidate::here("silent", "p4", VERSION, roomy.clone());
    silent.observation = None;
    match place(&[absent, old, silent], &l, VERSION) {
        Placement::Refused { refused } => {
            let limits: Vec<&str> = refused.iter().map(|r| r.limit.as_str()).collect();
            assert_eq!(limits, ["liveness", "version", "report"]);
            assert!(refused[1].observed.contains("an unknown version"));
        }
        other => panic!("{other:?}"),
    }
    let p = place(&[Candidate::here("n", "p1", VERSION, roomy)], &l, VERSION);
    assert_eq!(p.summary(), "placed on n for p1");
    let refused = place(
        &[Candidate::here(
            "n",
            "p1",
            VERSION,
            Observation {
                free_mb: Some(1),
                builders: Some(0),
                available_mem_mb: Some(1 << 20),
            },
        )],
        &l,
        VERSION,
    );
    assert!(refused
        .summary()
        .starts_with("no candidate has room: n is at its disk floor"));
}

#[test]
fn changing_the_floor_or_the_limit_in_their_one_source_changes_the_choice() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    let source = |floor_mb: u64, builders: u64| {
        std::fs::write(
            root.join("lib/rust_bin.sh"),
            format!("# the floor\nMJ_MIN_FREE_MB_DEFAULT={floor_mb}\n# the builders\nMJ_MAX_BUILDERS_DEFAULT={builders}\n"),
        )
        .unwrap();
    };
    let node = |name: &str, free_mb: u64, builders: u64| {
        Candidate::here(
            name,
            name,
            VERSION,
            Observation {
                free_mb: Some(free_mb),
                builders: Some(builders),
                available_mem_mb: Some(1 << 20),
            },
        )
    };
    let nodes = [node("small-disk", 20_000, 0), node("busy", 80_000, 3)];
    let chosen = |l: &Limits| match place(&nodes, l, VERSION) {
        Placement::Chosen { candidate, .. } => candidate.node,
        Placement::Refused { refused } => format!("none: {}", refused.last().unwrap().reason),
    };
    let none = |_: &str| None;

    source(10_240, 5);
    let l = Limits::read_with(root, &none);
    assert_eq!(l.min_free_mb_from, "lib/rust_bin.sh MJ_MIN_FREE_MB_DEFAULT");
    assert_eq!(
        l.max_builders_from,
        "lib/rust_bin.sh MJ_MAX_BUILDERS_DEFAULT"
    );
    assert_eq!(chosen(&l), "small-disk");

    // the floor rises to 35 GiB in its source: the small disk is passed over
    source(35_840, 5);
    assert_eq!(chosen(&Limits::read_with(root, &none)), "busy");

    // and the limit falls to 3 builders: nobody has room, and the refusal says so
    source(35_840, 3);
    let refused = chosen(&Limits::read_with(root, &none));
    assert_eq!(
        refused,
        "none: busy is at its builder limit: 3 builds running against limit 3 (lib/rust_bin.sh MJ_MAX_BUILDERS_DEFAULT)"
    );

    // the node's own environment overrides the file, as it does for a local build
    let env = |k: &str| (k == "MAJORDOMUS_MAX_BUILDERS").then(|| "0".to_string());
    assert_eq!(chosen(&Limits::read_with(root, &env)), "busy");

    // the memory gate's source is the offload declaration of I4829
    std::fs::create_dir_all(root.join(".ai/repo/offload")).unwrap();
    std::fs::write(
        root.join(".ai/repo/offload/derive.yaml"),
        "min_available_mem_gib: 9\n",
    )
    .unwrap();
    let l = Limits::read_with(root, &none);
    assert_eq!(
        (
            l.min_available_mem_gib,
            l.min_available_mem_gib_from.as_str()
        ),
        (9, ".ai/repo/offload/derive.yaml min_available_mem_gib")
    );
}

#[test]
fn this_repository_reads_its_floor_and_limit_from_lib_rust_bin_sh() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let l = Limits::read_with(&root, &|_| None);
    assert_eq!(l.min_free_mb_from, "lib/rust_bin.sh MJ_MIN_FREE_MB_DEFAULT");
    assert_eq!(
        l.max_builders_from,
        "lib/rust_bin.sh MJ_MAX_BUILDERS_DEFAULT"
    );
    let text = std::fs::read_to_string(root.join("lib/rust_bin.sh")).unwrap();
    assert!(text.contains(&format!("MJ_MIN_FREE_MB_DEFAULT={}\n", l.min_free_mb)));
    assert!(text.contains(&format!("MJ_MAX_BUILDERS_DEFAULT={}\n", l.max_builders)));
}

// ---------------------------------------------------------------- through a running server

const PLANTED: &str = "planted-credential-4881-xyzzy";

const SPENDER: &str = "id: I0003
milestone: fixture-milestone
title: The piece that spends
slug: issue-I0003
priority: p1
profile: implementation
objective: \"spend beyond its bound\"
scope:
  - examples
serves:
  - fixture-intent#the-case-passes
acceptance_criteria:
  - It is stopped
validation:
  - \"true\"
evidence_required:
  - proof
";

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(cwd)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The common fixture, its intent's plan critiqued so that its work may start, its policy
/// bounding a worker's run, a second issue that spends without end, and `origin` a local bare
/// remote holding its trunk: the fixture forge.
fn fixture() -> (Fixture, tempfile::TempDir) {
    let f = Fixture::new();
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
    let policy = std::fs::read_to_string(f.path(".ai/repo/policy.yaml")).unwrap();
    f.write(
        ".ai/repo/policy.yaml",
        &format!("{policy}\nworker:\n  max_tokens_per_run: 1000\n  max_cost_cents_per_run: 300\n  max_tokens_per_fan_out: 5000\n"),
    );
    f.write(".ai/repo/project/issues/I0003.yaml", SPENDER);
    f.commit("the plan is critiqued and a worker's run is bounded");
    let forge = tempfile::tempdir().unwrap();
    git(forge.path(), &["init", "-q", "--bare", "forge.git"]);
    let bare = forge.path().join("forge.git");
    git(
        &f.root(),
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    git(
        &f.root(),
        &["push", "-q", "origin", "HEAD:refs/heads/master"],
    );
    (f, forge)
}

fn fixture_worker() -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/forge/worker.sh"),
    )
    .unwrap()
}

type Seen = Arc<Mutex<Vec<(String, String, String, String)>>>;

/// The fixture forge's pull-request API: 201 with pull request 7 for a POST of a pull
/// request, 404 for anything else; every request kept (method, path, authorization, body).
fn stub_api() -> (String, Seen) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let mut body = String::new();
            let _ = std::io::Read::read_to_string(request.as_reader(), &mut body);
            let auth = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Authorization"))
                .map(|h| h.value.as_str().to_string())
                .unwrap_or_default();
            let path = request.url().to_string();
            let method = request.method().as_str().to_string();
            kept.lock()
                .unwrap()
                .push((method.clone(), path.clone(), auth, body));
            let (status, answer) = if method == "POST" && path.ends_with("/pulls") {
                (
                    201,
                    r#"{"number":7,"html_url":"https://forge.invalid/owner/repo/pull/7"}"#,
                )
            } else {
                (404, "{}")
            };
            let _ =
                request.respond(tiny_http::Response::from_string(answer).with_status_code(status));
        }
    });
    (url, seen)
}

/// A POST from the server's own page on this machine.
fn post(s: &common::Served, target: &str, body: &Value) -> (u16, Value) {
    let origin = format!("http://{}", s.address);
    let (status, _, text) = s.request_with(
        "POST",
        target,
        Some(&body.to_string()),
        &[("Origin", origin.as_str())],
    );
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The execution, once it stands in a final state.
fn settled(s: &common::Served, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let (status, body) = s.get(&format!("/api/v1/executions/get?id={id}"));
        assert_eq!(status, 200, "{body}");
        let state = body["state"].as_str().unwrap_or_default().to_string();
        if ["succeeded", "failed", "cancelled", "refused"].contains(&state.as_str()) {
            return body;
        }
        assert!(Instant::now() < deadline, "{id} never settled: {body}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn events(s: &common::Served, id: &str) -> String {
    let (status, body) = s.get(&format!("/api/v1/executions/events?id={id}&limit=1000"));
    assert_eq!(status, 200, "{body}");
    body.to_string()
}

/// A confirmed start of `issue`, through the preview the page asks first.
fn implement(s: &common::Served, issue: &str) -> (Value, Value) {
    let (status, preview) = post(
        s,
        "/api/v1/devtask/start",
        &json!({ "kind": "issue", "id": issue }),
    );
    assert_eq!(status, 200, "{preview}");
    let token = preview["confirmation"]["token"]
        .as_str()
        .unwrap_or_else(|| panic!("{preview}"))
        .to_string();
    let (status, started) = post(
        s,
        "/api/v1/devtask/start",
        &json!({ "kind": "issue", "id": issue, "confirmation": token }),
    );
    assert_eq!(status, 200, "{started}");
    (preview, started)
}

#[test]
fn a_confirmed_implement_runs_on_the_fixture_adapter_until_its_evidence_and_branch_and_is_delivered_on_the_fixture_forge(
) {
    let (f, forge) = fixture();
    let (api, seen) = stub_api();
    let worker = fixture_worker();
    let s = common::Served::start_with_env(
        &f.root(),
        &[],
        &[
            ("MAJORDOMUS_WORKER_ADAPTER", worker.to_str().unwrap()),
            ("MAJORDOMUS_FORGE_API", api.as_str()),
            ("MAJORDOMUS_FORGE_REPOSITORY", "owner/repo"),
            ("GH_TOKEN", PLANTED),
            // this machine's room is not what is under test: the bounds are lifted here, and
            // their refusals are the pure function's cases above
            ("MAJORDOMUS_MIN_FREE_MB", "0"),
            ("MAJORDOMUS_MAX_BUILDERS", "0"),
            ("MAJORDOMUS_MIN_AVAILABLE_MEM_GIB", "0"),
        ],
    );

    // the preview shows the bounds before anything starts
    let (preview, started) = implement(&s, "I0001");
    assert_eq!(preview["standing"], "preview");
    assert_eq!(preview["bounds"]["each"]["max_tokens"], 1000, "{preview}");
    assert_eq!(
        preview["bounds"]["each"]["max_cost_cents"], 300,
        "{preview}"
    );
    assert_eq!(preview["bounds"]["source"], ".ai/repo/policy.yaml worker");

    // the confirmed start is placed on this node's adapter and runs
    let answer = &started["started"][0];
    assert_eq!(answer["standing"], "started", "{started}");
    assert_eq!(answer["placement"]["standing"], "chosen", "{answer}");
    assert_eq!(answer["worker"], format!("adapter:{}", worker.display()));
    let id = answer["execution"]["id"].as_str().unwrap().to_string();
    let run = settled(&s, &id);
    assert_eq!(run["state"], "succeeded", "{run}");
    let output = &run["output"];
    assert_eq!(output["usage"]["tokens"], 120);
    assert_eq!(output["evidence"][0]["ok"], true, "{output}");
    let branch = output["pushed"]["branch"].as_str().unwrap().to_string();
    assert_eq!(branch, "feature/I0001-issue-I0001");
    let worktree = output["worktree"].as_str().unwrap();
    assert!(
        Path::new(worktree).join("implemented.txt").exists(),
        "it ran in the issue's worktree"
    );
    let on_forge = git(
        forge.path(),
        &[
            "--git-dir",
            "forge.git",
            "show",
            &format!("{branch}:implemented.txt"),
        ],
    );
    assert!(on_forge.starts_with("Implement I0001"), "{on_forge}");

    // the delivery is a separate execution, and opens the pull request on the fixture forge
    let (status, delivery) = post(
        &s,
        "/api/v1/executions/start",
        &json!({ "capability": "devtask.deliver", "input": { "execution": id } }),
    );
    assert_eq!(status, 200, "{delivery}");
    let delivery_id = delivery["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{delivery}"))
        .to_string();
    let delivered = settled(&s, &delivery_id);
    assert_eq!(delivered["state"], "succeeded", "{delivered}");
    assert_eq!(delivered["output"]["number"], 7);
    assert_eq!(delivered["output"]["merged"], false);
    let sent = seen.lock().unwrap().clone();
    assert_eq!(
        sent.len(),
        1,
        "one pull request opened, nothing merged: {sent:?}"
    );
    assert_eq!(sent[0].1, "/repos/owner/repo/pulls");
    assert_eq!(
        sent[0].2,
        format!("Bearer {PLANTED}"),
        "the node's own credential reached its forge"
    );
    assert!(sent.iter().all(|(_, path, _, _)| !path.contains("merge")));
    // the branch on the forge is where it was pushed, unmerged into the trunk
    let trunk = git(
        forge.path(),
        &["--git-dir", "forge.git", "rev-parse", "master"],
    );
    assert_ne!(trunk, output["pushed"]["commit"].as_str().unwrap());

    // a run that reaches its token bound is stopped, and says which
    let (_, spent) = implement(&s, "I0003");
    let spent_id = spent["started"][0]["execution"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let stopped = settled(&s, &spent_id);
    assert_eq!(stopped["state"], "failed", "{stopped}");
    let message = stopped["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("bound: the worker reached its tokens bound"),
        "{message}"
    );
    assert!(message.contains("of 1000"), "{message}");

    // the planted credential is in no input, no event and no answer of any execution: the
    // fixture worker, which prints what it sees, never saw it (only the push is given it)
    let (status, all) = s.get("/api/v1/executions?limit=100");
    assert_eq!(status, 200);
    let every: Vec<String> = [id.as_str(), delivery_id.as_str(), spent_id.as_str()]
        .iter()
        .flat_map(|e| [settled(&s, e).to_string(), events(&s, e)])
        .chain([all.to_string(), started.to_string(), delivery.to_string()])
        .collect();
    let said = events(&s, &id);
    assert!(
        said.contains("the worker sees GH_TOKEN=unset and MAJORDOMUS_FORGE_TOKEN=unset"),
        "the worker was handed the forge's credential: {said}"
    );
    for text in every {
        assert!(
            !text.contains(PLANTED),
            "the planted credential leaked: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(f.container());
}

#[test]
fn with_no_adapter_available_the_confirmed_run_stays_queued_and_says_why() {
    let (f, _forge) = fixture();
    let s = common::Served::start_with_env(
        &f.root(),
        &[],
        &[("MAJORDOMUS_WORKER_ADAPTER", "/no/such/fixture-worker")],
    );
    let (_, started) = implement(&s, "I0001");
    let answer = &started["started"][0];
    assert_eq!(answer["standing"], "queued", "{started}");
    let pending = answer["pending"].as_str().unwrap();
    assert!(
        pending.contains("the adapter /no/such/fixture-worker cannot run here"),
        "{pending}"
    );
    let id = answer["execution"]["id"].as_str().unwrap();
    let (_, now) = s.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(now["state"], "queued");
    assert!(events(&s, id).contains("not_placed"));
}
