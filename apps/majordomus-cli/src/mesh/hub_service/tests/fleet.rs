//! The broadcast of every update, its reading back, and the doctor's view of the service
//! (I4817), against the scripted host of the parent module.

use super::*;
use crate::mesh::hub_service::fleet::{
    self, BroadcastRun, FleetUpdate, Previous, BROADCAST_WITHIN_SECONDS, GONE_AFTER_SECONDS,
    LEASE_SECONDS, SCOPE, SESSION, TASK,
};

const NOW: u64 = 1_000_000;

fn at(s: u64) -> String {
    crate::peers::rfc3339(std::time::UNIX_EPOCH + Duration::from_secs(s))
}

/// One record of the update as `mesh.records` serves it, written by `author` on `node`.
fn rec(key: &str, node: &str, author: &str, machine: &str, result: &str, written: u64) -> Value {
    let u = FleetUpdate {
        machine: machine.into(),
        result: result.into(),
        detail: "d".into(),
        served: "1.3.0".into(),
        installed: "1.3.0".into(),
        ..FleetUpdate::default()
    };
    serde_json::json!({
        "key": key, "task": TASK, "kind": "outcome", "body": u.body(),
        "runtime": format!("{node}-r"), "author": author, "revision": 3,
        "history": [{ "written_at": at(written) }],
        "superseded_by": [],
    })
}

/// A record of the fake hub's own stream.
fn mine(key: &str, result: &str, written: u64) -> Value {
    rec(
        key,
        NODE,
        &format!("{STREAM}/{SESSION}"),
        "641bdb94",
        result,
        written,
    )
}

fn records(list: &[Value]) -> String {
    serde_json::json!({ "active": true, "records": list }).to_string()
}

/// A host on 1.3.0 everywhere: the update finds nothing to do.
fn current() -> Fake {
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .installed("1.3.0")
        .answer("curl -fsS -m", true, &latest("1.3.0"))
        .answer(&format!("{GIT} describe"), true, "v1.3.0\n");
    fake
}

fn broadcast_steps(r: &HubUpdateReport) -> Vec<&Step> {
    r.steps
        .iter()
        .filter(|s| s.line.starts_with("broadcast"))
        .collect()
}

/// The record the update posted, as JSON.
fn posted_record(fake: &Fake) -> Value {
    let posts = fake.posts.borrow();
    let (_, body) = posts
        .iter()
        .find(|(p, _)| p == "/api/v1/mesh/records")
        .expect("a record was posted");
    serde_json::from_str(body).unwrap()
}

#[test]
fn an_update_revises_its_record_in_its_stream_and_supersedes_across_streams() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());

    // this stream's record is revised at the revision read; an earlier claim is let go first
    let fake = current();
    *fake.records.borrow_mut() = records(&[
        mine("s1/r-1", "current", NOW - 3600),
        rec(
            "s9/r-9",
            "aaba18ea00",
            "s9/hub-update",
            "641bdb94",
            "current",
            NOW,
        ),
    ]);
    *fake.held.borrow_mut() = serde_json::json!({ "state": { "claims": [
        { "key": "s1/c-9", "state": { "state": "held" } },
        { "key": "s1/c-8", "state": { "state": "released" } },
    ]}})
    .to_string();
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok && r.result == "current", "{r:?}");
    let paths: Vec<String> = fake.posts.borrow().iter().map(|(p, _)| p.clone()).collect();
    assert_eq!(
        paths,
        [
            "/api/v1/mesh/claims/release",
            "/api/v1/mesh/claims",
            "/api/v1/mesh/records",
            "/api/v1/mesh/claims/release"
        ]
    );
    assert_eq!(fake.posts.borrow()[0].1, "{\"claim\":\"s1/c-9\"}");
    let claim: Value = serde_json::from_str(&fake.posts.borrow()[1].1).unwrap();
    assert_eq!(
        (claim["session"].as_str(), claim["mode"].as_str()),
        (Some(SESSION), Some("advisory"))
    );
    assert_eq!(claim["scope"][0], SCOPE);
    let written = posted_record(&fake);
    assert_eq!(written["record"], "s1/r-1", "a revision of its own record");
    assert_eq!(written["revision"], 3);
    assert!(
        written.get("supersedes").is_none(),
        "another node sharing the label is not this one"
    );
    assert_eq!(written["kind"], "outcome");
    assert_eq!(written["task"], TASK);
    assert_eq!(written["expires_at"], at(NOW + LEASE_SECONDS));
    assert_eq!(written["title"], "hub update on 641bdb94: current");
    let body = written["body"].as_str().unwrap();
    for line in [
        "machine: 641bdb94",
        "result: current",
        "published: 1.3.0",
        "installed: 1.3.0",
        "served: 1.3.0",
        "checkout: 1.3.0",
    ] {
        assert!(body.contains(line), "{line} in {body}");
    }
    let w: crate::mesh::records::RecordWrite = serde_json::from_value(written).unwrap();
    assert_eq!(w.sources.len(), 1, "the shape the mesh admits");
    let steps = broadcast_steps(&r);
    assert!(steps.iter().all(|st| st.ok == Some(true)), "{steps:?}");
    assert!(steps[2].line.contains("revising s1/r-1 at revision 3"));
    assert!(steps[0].line.contains("left by an earlier run"));
    let remembered = read_state(home.path()).broadcast.unwrap();
    assert!(remembered.ok && remembered.detail == "s2/r-2");

    // an earlier stream's record is superseded
    let fake = current();
    *fake.records.borrow_mut() = records(&[rec(
        "s0/r-0",
        NODE,
        "s0/hub-update",
        "641bdb94",
        "updated",
        NOW - 60,
    )]);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    let written = posted_record(&fake);
    assert_eq!(written["supersedes"], "s0/r-0");
    assert!(written.get("record").is_none());
    assert!(broadcast_steps(&r)[1].line.contains("superseding s0/r-0"));

    // the first record of a node supersedes nothing, and a node without a name is its id
    let fake = current();
    *fake.machine.borrow_mut() = None;
    with_fake!(fake, Manager::Launchd, false, h);
    update(&h, &s, RELEASE_BASE, true, false);
    let written = posted_record(&fake);
    assert!(written.get("supersedes").is_none() && written.get("record").is_none());
    assert_eq!(written["title"], "hub update on 641bdb94: current");
}

#[test]
fn an_update_through_anything_but_the_launcher_still_broadcasts() {
    let home = tempfile::tempdir().unwrap();
    let mut s = spec(Manager::Launchd, home.path());
    s.executable = home.path().join("target/debug/majordomus");
    let fake = current();
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert_eq!(r.result, "skipped");
    assert_eq!(
        posted_record(&fake)["title"],
        "hub update on 641bdb94: skipped"
    );
    assert!(
        read_state(home.path()).broadcast.is_none(),
        "no state without the lock"
    );
    // and a staging run asks nobody
    let fake = current();
    with_fake!(fake, Manager::Launchd, true, h);
    update(&h, &s, RELEASE_BASE, true, false);
    assert!(fake.posts.borrow().is_empty());
}

#[test]
fn a_broadcast_that_cannot_be_written_is_a_failed_step_and_never_the_result() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    let failed = |r: &HubUpdateReport| -> String {
        let steps = broadcast_steps(r);
        let last = steps.last().expect("a broadcast step");
        assert_eq!(last.ok, Some(false), "{r:?}");
        last.output.clone()
    };
    let remembered = || read_state(home.path()).broadcast.unwrap();

    // a hub whose mesh does not run is asked once, without waiting, when it was not restarted
    let fake = current();
    fake.mesh_from.set(u64::MAX);
    *fake.reason.borrow_mut() = Some("mesh off".into());
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok && r.result == "current");
    assert_eq!(failed(&r), "the hub runs no mesh: mesh off");
    assert_eq!(fake.clock.get(), NOW, "no wait");
    assert_eq!(
        remembered(),
        BroadcastRun {
            at: NOW,
            ok: false,
            detail: "the hub runs no mesh: mesh off".into()
        }
    );
    *fake.reason.borrow_mut() = None;
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(failed(&r).contains("gives no reason"));
    assert!(fake.posts.borrow().is_empty());

    // a hub that does not answer at all
    let fake = current();
    fake.serving(None);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert_eq!(failed(&r), "the hub does not answer");

    // a mesh that answers no records
    let fake = current();
    *fake.records.borrow_mut() = "{\"active\":false}".into();
    with_fake!(fake, Manager::Launchd, false, h);
    assert_eq!(
        failed(&update(&h, &s, RELEASE_BASE, true, false)),
        "the hub answers no records"
    );

    // a refused claim writes nothing more
    let fake = current();
    fake.refuse.borrow_mut().push("/api/v1/mesh/claims".into());
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok);
    assert_eq!(failed(&r), "422 refused");
    assert_eq!(fake.posts.borrow().len(), 1);
    assert_eq!(remembered().detail, "422 refused");

    // a refused record still lets the claim go
    let fake = current();
    fake.refuse.borrow_mut().push("/api/v1/mesh/records".into());
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    let steps = broadcast_steps(&r);
    assert_eq!((steps[1].ok, steps[2].ok), (Some(false), Some(true)));
    assert!(!remembered().ok);

    // the deadline: passed before the claim, nothing is posted
    let fake = current();
    fake.cost.set(12);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(failed(&r).contains("before the claim"));
    assert!(fake.posts.borrow().is_empty());
    // passed after the claim: no record, the claim let go
    let fake = current();
    fake.cost.set(10);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    let steps = broadcast_steps(&r);
    assert!(steps[1].output.contains("before the record"), "{steps:?}");
    assert_eq!(
        fake.posts
            .borrow()
            .iter()
            .map(|(p, _)| p.as_str())
            .collect::<Vec<_>>(),
        ["/api/v1/mesh/claims", "/api/v1/mesh/claims/release"]
    );
}

#[test]
fn after_a_restart_the_broadcast_waits_for_the_mesh_within_its_deadline() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    // the mesh comes up six seconds after the restart: two waits
    let fake = behind();
    fake.restarts_onto(&[Some("1.3.0")]);
    fake.mesh_from.set(NOW + 6);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert_eq!(r.result, "updated", "{r:?}");
    assert!(read_state(home.path()).broadcast.unwrap().ok);
    assert!(fake.clock.get() >= NOW + 6);

    // a mesh that never comes up is given up at the deadline
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    let fake = behind();
    fake.restarts_onto(&[Some("1.3.0")]);
    fake.mesh_from.set(u64::MAX);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok && r.result == "updated");
    let b = read_state(home.path()).broadcast.unwrap();
    assert!(!b.ok && b.detail.contains("runs no mesh"));
    let waited = fake.clock.get() - b.at;
    assert!(
        (BROADCAST_WITHIN_SECONDS..=BROADCAST_WITHIN_SECONDS + 3).contains(&waited),
        "{waited}"
    );
}

#[test]
fn every_nodes_last_update_is_read_back_by_node_newest_and_not_retired() {
    let mut superseded = rec("a/4", "n2", "a/x", "m2", "current", 30);
    superseded["superseded_by"] = serde_json::json!(["a/5"]);
    let list = serde_json::json!({ "records": [
        rec("a/1", "n1", "a/x", "same", "current", 10),
        rec("a/2", "n1", "a/x", "same", "updated", 20),
        rec("a/3", "n1", "a/x", "same", "failed", 15),
        superseded,
        rec("a/6", "n3", "a/x", "same", "deferred", 5),
        { "key": "a/7", "task": "other", "body": "machine: m4", "runtime": "n4-r" },
        { "key": "a/8", "task": TASK, "body": "result: current", "runtime": "n5-r" },
        { "key": "a/9", "task": TASK },
        { "key": "a/10", "task": TASK, "body": "machine: m6\nresult: current" },
        { "key": "a/11", "task": TASK, "body": "machine: m7", "runtime": "n7-r" },
    ]});
    let got = fleet::fleet(&list, 100);
    let seen: Vec<(&str, &str, &str, u64)> = got
        .iter()
        .map(|u| (u.node.as_str(), u.machine.as_str(), u.result.as_str(), u.at))
        .collect();
    assert_eq!(
        seen,
        [
            ("n1", "same", "updated", 20),
            ("n3", "same", "deferred", 5),
            ("n7", "m7", "", 0),
        ],
        "two nodes sharing a label stay two"
    );
    assert_eq!((got[0].key.as_str(), got[0].revision), ("a/2", 3));
    assert_eq!(got[0].author, "a/x");
    // a record past its lease by more than a day is a retired machine's
    assert_eq!(fleet::fleet(&list, 20 + GONE_AFTER_SECONDS + 1).len(), 0);
    assert!(fleet::fleet(&serde_json::json!({}), 0).is_empty());
}

#[test]
fn free_text_reaches_the_record_as_one_admissible_line() {
    assert_eq!(
        fleet::one_line("\u{1b}[31mred\u{1b}[0m\tand\n\u{7}bell  \u{1b}x", 100),
        "red and bell x"
    );
    // cut by bytes at a character boundary
    let cut = fleet::one_line(&"é".repeat(10), 5);
    assert_eq!(cut, "éé");
    assert_eq!(fleet::one_line(&"a".repeat(3000), 2000).len(), 2000);
    let u = FleetUpdate {
        machine: "m\u{1b}[1m".into(),
        detail: "a\nb  c".into(),
        ..FleetUpdate::default()
    };
    let body = u.body();
    assert!(body.starts_with("machine: m\n") && body.ends_with("detail: a b c"));
    let r = fleet::record(&u, &Previous::None, 0);
    let write: crate::mesh::records::RecordWrite = serde_json::from_value(r).unwrap();
    assert!(write
        .body
        .unwrap()
        .chars()
        .all(|c| c == '\n' || !c.is_control()));
}

#[test]
fn status_names_every_nodes_update_and_this_nodes_own_without_failing() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    for r in render(&s) {
        write_file(&r.path, &r.content).unwrap();
    }
    let state = |broadcast: Option<BroadcastRun>| UpdateState {
        last: Some(UpdateRun {
            at: NOW - 60,
            result: "current".into(),
            detail: "d".into(),
        }),
        broadcast,
        ..UpdateState::default()
    };
    write_state(home.path(), &state(None)).unwrap();
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .installed("1.3.0")
        .answer("launchctl print gui", true, "state = running")
        .answer("curl -fsS -m", true, &latest("1.3.0"));
    with_fake!(fake, Manager::Launchd, false, h);
    let checks_of = |list: String| -> Vec<HubCheck> {
        *fake.records.borrow_mut() = list;
        let r = status(&h, &s, true, RELEASE_BASE);
        assert!(r.ok, "another node never fails this one: {:?}", r.checks);
        r.checks
            .into_iter()
            .filter(|c| c.name == "fleet_updates" || c.name == "broadcast")
            .collect()
    };
    let fresh = checks_of(records(&[
        mine("a/1", "current", NOW - 60),
        rec("a/2", "n2", "a/y", "m2", "updated", NOW - 120),
    ]));
    assert_eq!(fresh[0].level, Level::Pass, "{fresh:?}");
    assert!(fresh[0]
        .detail
        .contains("641bdb94 (641bdb94) current serving 1.3.0 installed 1.3.0 (60s ago)"));
    assert!(fresh[0].detail.contains("m2 (n2) updated"));
    assert_eq!(fresh[1].level, Level::Pass, "{fresh:?}");
    assert!(fresh[1].detail.contains("a/1 at revision 3"));

    for (other, name) in [
        (
            rec("a/3", "n3", "a/y", "m3", "rolled_back", NOW - 60),
            "m3 (n3)",
        ),
        (
            rec("a/4", "n4", "a/y", "m4", "current", NOW - LEASE_SECONDS - 1),
            "m4 (n4)",
        ),
        (rec("a/5", "n5", "a/y", "m5", "", NOW - 60), "m5 (n5)"),
    ] {
        let c = checks_of(records(&[mine("a/1", "current", NOW - 60), other]));
        assert_eq!(c[0].level, Level::Warn, "{name}");
        assert!(
            c[0].detail.ends_with(&format!("look at {name}")),
            "{}",
            c[0].detail
        );
        assert!(c[0].remedy.is_some());
    }

    // this node's own record: missing, stale, or the last broadcast failed
    let missing = checks_of(records(&[rec("a/2", "n2", "a/y", "m2", "current", NOW)]));
    assert_eq!(missing[1].level, Level::Warn);
    assert!(missing[1]
        .detail
        .contains("no update record of this node (641bdb94)"));
    let stale = checks_of(records(&[mine("a/1", "current", NOW - LEASE_SECONDS - 1)]));
    assert_eq!(stale[1].level, Level::Warn);
    assert!(stale[1].detail.contains("is 7201s old"));
    write_state(
        home.path(),
        &state(Some(BroadcastRun {
            at: NOW - 5,
            ok: false,
            detail: "422 refused".into(),
        })),
    )
    .unwrap();
    let refused = checks_of(records(&[mine("a/1", "current", NOW - 60)]));
    assert_eq!(refused[1].level, Level::Warn);
    assert!(refused[1]
        .detail
        .ends_with("the last broadcast, 5s ago, failed: 422 refused"));

    let none = checks_of(records(&[]));
    assert!(none[0].detail.contains("no hub has broadcast"));
    let off = checks_of("{\"active\":false}".into());
    assert_eq!(off.len(), 1);
    assert!(off[0].detail.contains("answers no records"));
}

#[test]
fn the_installed_unit_names_the_checkout_and_the_executable_it_is_judged_by() {
    let home = tempfile::tempdir().unwrap();
    let elsewhere = |mut s: Spec| {
        s.repo = PathBuf::from("/where/the/doctor/runs");
        s.executable = PathBuf::from("/x/target/debug/majordomus");
        s
    };
    // no unit: the spec as it is, and nothing renders where no manager runs
    let s = spec(Manager::Launchd, home.path());
    assert_eq!(
        fleet::installed(&elsewhere(s.clone())),
        elsewhere(s.clone())
    );
    let none = spec(Manager::Unsupported, home.path());
    assert_eq!(fleet::installed(&none), none);

    let mut s = spec(Manager::Launchd, home.path());
    s.repo = PathBuf::from("/srv/mj/hub & <\"repo\">");
    let hub = render(&s)[0].clone();
    write_file(&hub.path, &hub.content).unwrap();
    assert_eq!(fleet::installed(&elsewhere(s.clone())), s);

    for (repo, exe) in [
        ("/srv/mj/hub 100%", "/opt/m \"j\"\\x/majordomus$"),
        ("/srv/mj/hub", "/opt/plain/majordomus"),
    ] {
        let mut s = spec(Manager::SystemdUser, home.path());
        s.repo = PathBuf::from(repo);
        s.executable = PathBuf::from(exe);
        let hub = render(&s)[0].clone();
        write_file(&hub.path, &hub.content).unwrap();
        assert_eq!(fleet::installed(&elsewhere(s.clone())), s, "{exe}");
    }
}

#[test]
fn the_doctor_judges_the_service_on_a_declared_hub_alone() {
    let home = tempfile::tempdir().unwrap();
    let mut s = spec(Manager::Launchd, home.path());
    s.repo = home.path().join("hub");
    std::fs::create_dir_all(&s.repo).unwrap();
    let fake = Fake::new();
    with_fake!(fake, Manager::Launchd, false, h);
    assert!(fleet::doctor_check(&h, &s, false).is_none());
    assert!(
        fake.calls.borrow().is_empty(),
        "nothing is asked on another machine"
    );

    let units = render(&s);
    for r in &units {
        write_file(&r.path, &r.content).unwrap();
    }
    fake.serving(Some("1.3.0"))
        .answer("launchctl print gui", true, "state = running");
    let held = fleet::doctor_check(&h, &s, true).unwrap();
    assert!(held.ok && held.remediation.is_none(), "{held:?}");
    assert!(held.detail.contains("serving 1.3.0"));

    // missing, drifted, silent
    std::fs::remove_file(&units[1].path).unwrap();
    std::fs::write(&units[0].path, "hand-made").unwrap();
    fake.serving(None);
    let owed = fleet::doctor_check(&h, &s, true).unwrap();
    assert!(owed.ok, "a warning");
    assert!(owed.remediation.is_some());
    for needle in [
        "is missing",
        "differs from what this release renders",
        "nothing answers",
    ] {
        assert!(owed.detail.contains(needle), "{needle}: {}", owed.detail);
    }

    // written as rendered but not loaded; then loaded but not running
    for r in &units {
        write_file(&r.path, &r.content).unwrap();
    }
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .answer("launchctl print gui", false, "");
    with_fake!(fake, Manager::Launchd, false, h);
    assert!(fleet::doctor_check(&h, &s, true)
        .unwrap()
        .detail
        .contains("is not loaded or disabled"));
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .answer("launchctl print gui", true, "state = waiting");
    with_fake!(fake, Manager::Launchd, false, h);
    let idle = fleet::doctor_check(&h, &s, true).unwrap();
    assert!(idle
        .detail
        .contains("dev.majordomus.hub is loaded but not running"));
    assert!(
        !idle.detail.contains("hub-update is loaded"),
        "the update agent runs by its timer"
    );

    // a unit that points at a deleted checkout and executable
    std::fs::remove_dir_all(&s.repo).unwrap();
    std::fs::remove_file(&s.executable).unwrap();
    let gone = fleet::doctor_check(&h, &s, true).unwrap();
    assert!(gone.detail.contains("serves") && gone.detail.contains("which is not there"));
    assert!(gone.detail.contains("runs") && gone.detail.contains("majordomus, which is not there"));

    let fake = Fake::new();
    with_fake!(fake, Manager::Unsupported, false, h);
    let other = fleet::doctor_check(&h, &spec(Manager::Unsupported, home.path()), true).unwrap();
    assert!(other.detail.contains("neither launchd nor systemd"));
}
