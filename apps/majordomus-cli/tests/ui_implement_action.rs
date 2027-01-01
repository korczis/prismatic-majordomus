//! Implement from the issue, milestone and intent inspectors of `/ui` (I4880).
//!
//! The owner's order of 2026-11-30: open an issue or a milestone on `/ui`, see its details
//! and click Implement. These tests hold what that click may and may not do, through the
//! router every request of the server meets:
//! - each inspector shows the record, what its work has reached (`plan.flight`) and one
//!   Implement panel naming the capability and route it asks, rendered disabled for the
//!   script to enable, with no browser dialog anywhere;
//! - the confirmation is the server's: a first request is a preview that starts nothing, a
//!   start carrying no confirmation, a forged one, or one issued for another issue or key is
//!   refused with the reason;
//! - a caller from another machine or another origin is refused by the router before
//!   anything runs (ADR 0126);
//! - with no worker attached a confirmed start holds one queued execution that says why, and
//!   two confirmed starts sent at once (a double click, two tabs) answer that one id;
//! - a milestone starts exactly the issues its waves admit now, each once, and names the rest.
//!
//! They prove the criterion
//! `any-work-is-implemented-from-the-ui-through-the-mesh#a-work-page-offers-implement`.

mod common;

use std::net::IpAddr;

use common::Fixture;
use majordomus_cli::capability::HttpMethod;
use majordomus_cli::http::access::{Access, MIN_TOKEN_BYTES};
use majordomus_cli::http::{Request, Router};
use serde_json::{json, Value};

const START: &str = "/api/v1/devtask/start";

const SECOND: &str = "id: I0002
milestone: fixture-milestone
title: The piece that waits for the first
slug: issue-I0002
priority: p1
profile: implementation
objective: \"Do the piece that waits for the first.\"
scope:
  - docs
depends_on:
  - I0001
serves:
  - fixture-intent#the-case-passes
acceptance_criteria:
  - The second piece is done
validation:
  - \"true\"
evidence_required:
  - proof
";

/// The common fixture, its intent's plan critiqued so that its work may start.
fn fixture() -> Fixture {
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
    f.commit("the plan is critiqued");
    f
}

fn served(f: &Fixture) -> (majordomus_cli::app::App, Router) {
    let app = common::load_app(f);
    let router = Router::new(app.context.clone(), "test");
    (app, router)
}

/// A page, as a browser on this machine asks the running server for it.
fn page(s: &common::Served, target: &str) -> String {
    let (status, _, body) = s.request("GET", target, None);
    assert_eq!(status, 200, "{target}: {body}");
    body
}

/// A POST to the start route from `address`, with `headers`.
fn post_from(
    router: &Router,
    address: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> (u16, Value) {
    let req = Request::bind(HttpMethod::Post, START, &body)
        .with_headers(
            headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
        .with_remote(Some(address.parse::<IpAddr>().unwrap()));
    let response = router.handle(&req);
    let answer = serde_json::from_str(&response.body.text()).unwrap_or(Value::Null);
    (response.status, answer)
}

/// A POST from the server's own page on this machine.
fn post(router: &Router, body: Value) -> (u16, Value) {
    post_from(
        router,
        "127.0.0.1",
        &[
            ("Host", "127.0.0.1:8741"),
            ("Origin", "http://127.0.0.1:8741"),
        ],
        body,
    )
}

fn token(preview: &Value) -> String {
    preview["confirmation"]["token"]
        .as_str()
        .unwrap_or_else(|| panic!("a preview with a confirmation: {preview}"))
        .to_string()
}

#[test]
fn each_inspector_shows_its_details_its_delivery_and_one_implement_action() {
    let f = fixture();
    let s = common::Served::start(&f.root(), &[]);
    for (target, kind, id) in [
        ("/ui/prs?issue=I0001", "issue", "I0001"),
        (
            "/ui/roadmap?milestone=fixture-milestone",
            "milestone",
            "fixture-milestone",
        ),
        (
            "/ui/roadmap?intent=fixture-intent",
            "intent",
            "fixture-intent",
        ),
    ] {
        let html = page(&s, target);
        assert_eq!(
            html.matches("data-mj-implement=\"").count(),
            1,
            "{target}: one Implement action"
        );
        assert!(
            html.contains(&format!("data-mj-implement=\"{kind}\"")),
            "{target}"
        );
        assert!(
            html.contains(&format!("data-mj-implement-id=\"{id}\"")),
            "{target}"
        );
        assert!(
            html.contains(&format!("data-mj-implement-start=\"{START}\"")),
            "{target}: the route is the registry's"
        );
        assert!(
            html.contains("data-mj-implement-capability=\"devtask.start\""),
            "{target}"
        );
        // the kit's classes and the page's one module, no dialog of the browser's
        assert!(html.contains("mj-btn mj-btn--accent"), "{target}");
        assert!(html.contains("data-moves-lib="), "{target}");
        assert!(!html.contains("window.confirm"), "{target}");
        // what the work has reached, as plan.flight derives it
        assert!(
            html.contains("Delivery of "),
            "{target}: the delivery chain"
        );
        assert!(
            html.contains("/cockpit/capabilities/plan.flight"),
            "{target}"
        );
    }
    // the issue's details are the plan's
    let issue = page(&s, "/ui/prs?issue=I0001");
    assert!(issue.contains("The bounded piece of work"), "{issue}");
    assert!(issue.contains("Delivery of I0001"), "{issue}");
}

#[test]
fn only_the_servers_own_confirmation_starts_and_nothing_else_does() {
    let f = fixture();
    f.write(".ai/repo/project/issues/I0002.yaml", SECOND);
    f.commit("plan: a second issue");
    let (app, router) = served(&f);
    let executions = || app.context.executions.store().len();

    let (status, preview) = post(&router, json!({ "kind": "issue", "id": "I0001" }));
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["standing"], "preview");
    assert_eq!(preview["effect"], "repository_mutation");
    assert_eq!(preview["admitted"][0]["issue"], "I0001");
    assert_eq!(preview["admitted"][0]["idempotency_key"], "implement-I0001");
    let confirmation = token(&preview);
    assert_eq!(executions(), 0, "a preview starts nothing");

    // a start the server did not confirm is refused with the reason, and starts nothing
    let (status, forged) = post(
        &router,
        json!({ "kind": "issue", "id": "I0001", "confirmation": "0123456789abcdef" }),
    );
    assert_eq!(status, 422, "{forged}");
    assert!(
        forged["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("unconfirmed: this server did not issue that confirmation"),
        "{forged}"
    );
    // nor does one issued for another issue, or for another key
    let (status, other) = post(
        &router,
        json!({ "kind": "issue", "id": "I0002", "confirmation": confirmation }),
    );
    assert_eq!(status, 422, "{other}");
    assert!(
        other["error"]["message"]
            .as_str()
            .unwrap()
            .contains("issued for issue:I0001, not for issue:I0002"),
        "{other}"
    );
    let (status, key) = post(
        &router,
        json!({ "kind": "issue", "id": "I0001", "idempotency_key": "click-2", "confirmation": confirmation }),
    );
    assert_eq!(status, 422, "{key}");
    assert!(
        key["error"]["message"]
            .as_str()
            .unwrap()
            .contains("I0001 under click-2"),
        "{key}"
    );
    assert_eq!(executions(), 0);

    // the confirmation starts one execution: queued, with no worker attached, saying why
    let (status, started) = post(
        &router,
        json!({ "kind": "issue", "id": "I0001", "confirmation": confirmation }),
    );
    assert_eq!(status, 200, "{started}");
    assert_eq!(started["standing"], "started");
    let run = &started["started"][0];
    assert_eq!(run["standing"], "queued", "{started}");
    assert!(run["pending"]
        .as_str()
        .unwrap()
        .starts_with("no worker is attached"));
    assert_eq!(run["execution"]["state"], "queued");
    assert_eq!(run["execution"]["capability"], "devtask.run");
    assert!(
        run.get("worktree").is_none(),
        "no worktree before it is placed"
    );
    assert_eq!(executions(), 1);
}

#[test]
fn another_machine_or_another_origin_is_refused_before_anything_runs() {
    let f = fixture();
    let (app, router) = served(&f);
    let access = "x".repeat(MIN_TOKEN_BYTES);
    let router = router.with_access(Access::with_token(Some(&access)).unwrap());
    let bearer = format!("Bearer {access}");
    let (_, preview) = post(&router, json!({ "kind": "issue", "id": "I0001" }));
    let confirmation = token(&preview);
    let start = json!({ "kind": "issue", "id": "I0001", "confirmation": confirmation });

    let tailnet = "100.64.0.1";
    let auth = [("authorization", bearer.as_str())];
    for body in [json!({ "kind": "issue", "id": "I0001" }), start.clone()] {
        // Outside the LAN, access is checked before the start route is reached.
        let (status, denied) = post_from(&router, tailnet, &[], body.clone());
        assert_eq!(status, 401, "{denied}");
        assert_eq!(denied["error"]["code"], "unauthorized", "{denied}");
        // A valid token admits the caller but never authorizes a remote start.
        for (address, headers) in [
            ("192.168.100.30", &[][..]),
            ("::ffff:10.0.0.2", &[][..]),
            (tailnet, &auth[..]),
        ] {
            let (status, refused) = post_from(&router, address, headers, body.clone());
            assert_eq!(status, 403, "{address}: {refused}");
            assert_eq!(refused["error"]["code"], "forbidden", "{refused}");
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("devtask.start"),
                "the router names what it refused: {refused}"
            );
        }
    }
    // a page of another origin on this machine: refused by the router, by name
    let (status, foreign) = post_from(
        &router,
        "127.0.0.1",
        &[
            ("Host", "127.0.0.1:8741"),
            ("Origin", "https://evil.example"),
        ],
        start.clone(),
    );
    assert_eq!(status, 403, "{foreign}");
    assert!(
        foreign["error"]["message"]
            .as_str()
            .unwrap()
            .contains("from origin 'https://evil.example' is refused"),
        "{foreign}"
    );
    // a domain made to resolve here: refused before any surface answers
    let (status, rebound) = post_from(
        &router,
        "127.0.0.1",
        &[
            ("Host", "evil.example:8741"),
            ("Origin", "http://evil.example:8741"),
        ],
        start,
    );
    assert_eq!(status, 403, "{rebound}");
    assert_eq!(app.context.executions.store().len(), 0, "nothing ran");
}

#[test]
fn a_double_click_and_a_second_tab_answer_one_execution() {
    let f = fixture();
    let (app, router) = served(&f);
    let (_, first_tab) = post(&router, json!({ "kind": "issue", "id": "I0001" }));
    let (_, second_tab) = post(&router, json!({ "kind": "issue", "id": "I0001" }));
    let tokens = [token(&first_tab), token(&second_tab)];
    assert_ne!(tokens[0], tokens[1], "each preview issues its own");

    // four confirmed starts released together: two clicks in each tab
    let barrier = std::sync::Barrier::new(4);
    let ids: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|n| {
                let (router, barrier, token) = (&router, &barrier, tokens[n % 2].clone());
                scope.spawn(move || {
                    barrier.wait();
                    let (status, answer) = post(
                        router,
                        json!({ "kind": "issue", "id": "I0001", "confirmation": token }),
                    );
                    assert_eq!(status, 200, "{answer}");
                    answer["started"][0]["execution"]["id"]
                        .as_str()
                        .unwrap()
                        .to_string()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(
        ids.iter().all(|id| *id == ids[0]),
        "more than one execution: {ids:?}"
    );
    assert_eq!(app.context.executions.store().len(), 1);
}

#[test]
fn a_milestone_starts_what_its_waves_admit_now_each_once_and_names_the_rest() {
    let f = fixture();
    f.write(".ai/repo/project/issues/I0002.yaml", SECOND);
    f.commit("plan: a second issue");
    let (app, router) = served(&f);
    let (status, preview) = post(
        &router,
        json!({ "kind": "milestone", "id": "fixture-milestone" }),
    );
    assert_eq!(status, 200, "{preview}");
    let admitted: Vec<&str> = preview["admitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["issue"].as_str().unwrap())
        .collect();
    assert_eq!(admitted, ["I0001"], "{preview}");
    assert_eq!(preview["left"][0]["issue"], "I0002");
    assert!(
        preview["left"][0]["why"]
            .as_str()
            .unwrap()
            .contains("waits for I0001"),
        "{preview}"
    );
    let (status, started) = post(
        &router,
        json!({ "kind": "milestone", "id": "fixture-milestone", "confirmation": token(&preview) }),
    );
    assert_eq!(status, 200, "{started}");
    let issues: Vec<&str> = started["started"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["issue"].as_str().unwrap())
        .collect();
    assert_eq!(issues, ["I0001"]);
    assert_eq!(app.context.executions.store().len(), 1);

    // the intent over the same milestone admits the same issue, under the same key: the same
    // execution
    let (_, intent) = post(&router, json!({ "kind": "intent", "id": "fixture-intent" }));
    let (_, again) = post(
        &router,
        json!({ "kind": "intent", "id": "fixture-intent", "confirmation": token(&intent) }),
    );
    assert_eq!(again["started"][0]["standing"], "deduplicated", "{again}");
    assert_eq!(app.context.executions.store().len(), 1);
}
