//! The broadcast of every update, its reading back, and the doctor's view of the service
//! (I4817), against the scripted host of the parent module.

use super::*;
use crate::mesh::hub_service::fleet::{self, FleetUpdate, LEASE_SECONDS, SCOPE, SESSION, TASK};

const NOW: u64 = 1_000_000;

fn at(s: u64) -> String {
    crate::peers::rfc3339(std::time::UNIX_EPOCH + Duration::from_secs(s))
}

/// One record of the update as `mesh.records` serves it.
fn rec(key: &str, machine: &str, result: &str, written: u64, superseded: bool) -> Value {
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
        "history": [{ "written_at": at(written) }],
        "superseded_by": if superseded { vec!["x/r"] } else { vec![] },
    })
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

#[test]
fn an_update_broadcasts_its_result_superseding_the_machines_previous_record() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    let fake = current();
    *fake.records.borrow_mut() = records(&[
        rec("s1/r-1", "641bdb94", "current", NOW - 3600, false),
        rec("s0/r-0", "641bdb94", "updated", NOW - 7000, true),
        rec("s1/r-9", "aaba18ea", "current", NOW - 60, false),
    ]);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok && r.result == "current", "{r:?}");
    let posts = fake.posts.borrow().clone();
    let paths: Vec<&str> = posts.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/api/v1/mesh/claims",
            "/api/v1/mesh/records",
            "/api/v1/mesh/claims/release"
        ]
    );
    let claim: Value = serde_json::from_str(&posts[0].1).unwrap();
    assert_eq!(claim["session"], SESSION);
    assert_eq!(claim["mode"], "advisory");
    assert_eq!(claim["scope"][0], SCOPE);
    let written: Value = serde_json::from_str(&posts[1].1).unwrap();
    assert_eq!(written["kind"], "outcome");
    assert_eq!(written["task"], TASK);
    assert_eq!(written["supersedes"], "s1/r-1", "the machine's live record");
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
    // the shape the mesh admits, with nothing it does not know
    let w: crate::mesh::records::RecordWrite = serde_json::from_value(written).unwrap();
    assert_eq!(w.sources.len(), 1);
    assert_eq!(posts[2].1, "{\"claim\":\"s2/c-1\"}");
    let steps = broadcast_steps(&r);
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|st| st.ok == Some(true)));
    assert!(steps[1].line.contains("superseding s1/r-1"));

    // the first record of a machine supersedes nothing
    let fake = current();
    with_fake!(fake, Manager::Launchd, false, h);
    update(&h, &s, RELEASE_BASE, true, false);
    let written: Value = serde_json::from_str(&fake.posts.borrow()[1].1).unwrap();
    assert!(written.get("supersedes").is_none());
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

    // a hub whose mesh does not run, asked until it gives up
    let fake = current();
    *fake.records.borrow_mut() = "{\"active\":false,\"reason\":\"mesh off\"}".into();
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok && r.result == "current");
    assert_eq!(failed(&r), "the hub runs no mesh: mesh off");
    *fake.records.borrow_mut() = "{\"active\":false}".into();
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(failed(&r).contains("gives no reason"));
    assert!(fake.posts.borrow().is_empty());

    // a hub that does not answer at all
    let fake = current();
    fake.serving(None);
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert_eq!(failed(&r), "the hub does not answer");

    // a node that says no name
    let fake = current();
    *fake.machine.borrow_mut() = None;
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok);
    assert!(failed(&r).contains("node's name"));

    // a refused claim writes nothing more
    let fake = current();
    fake.refuse.borrow_mut().push("/api/v1/mesh/claims".into());
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok);
    assert_eq!(failed(&r), "422 refused");
    assert_eq!(fake.posts.borrow().len(), 1);

    // a refused record still lets the claim go
    let fake = current();
    fake.refuse.borrow_mut().push("/api/v1/mesh/records".into());
    with_fake!(fake, Manager::Launchd, false, h);
    let r = update(&h, &s, RELEASE_BASE, true, false);
    assert!(r.ok);
    let steps = broadcast_steps(&r);
    assert_eq!(steps[1].ok, Some(false));
    assert_eq!(steps[2].ok, Some(true));
    assert_eq!(fake.posts.borrow().len(), 3);
}

#[test]
fn every_machines_last_update_is_read_back_newest_and_not_superseded() {
    let list = serde_json::json!({ "records": [
        rec("a/1", "m1", "current", 10, false),
        rec("a/2", "m1", "updated", 20, false),
        rec("a/3", "m1", "failed", 15, false),
        rec("a/4", "m2", "current", 30, true),
        rec("a/5", "m3", "deferred", 5, false),
        { "key": "a/6", "task": "other", "body": "machine: m4" },
        { "key": "a/7", "task": TASK, "body": "result: current" },
        { "key": "a/8", "task": TASK },
        { "key": "a/9", "task": TASK, "body": "machine: m5\nresult: current" },
    ]});
    let got = fleet::fleet(&list);
    let seen: Vec<(&str, &str, u64)> = got
        .iter()
        .map(|u| (u.machine.as_str(), u.result.as_str(), u.at))
        .collect();
    assert_eq!(
        seen,
        [
            ("m1", "updated", 20),
            ("m3", "deferred", 5),
            ("m5", "current", 0)
        ]
    );
    assert_eq!(got[0].key, "a/2");
    assert_eq!(got[0].served, "1.3.0");
    assert!(fleet::fleet(&serde_json::json!({})).is_empty());
    // a detail of many lines is one line of the body
    let u = FleetUpdate {
        machine: "m".into(),
        detail: "a\nb  c".into(),
        ..FleetUpdate::default()
    };
    assert!(u.body().ends_with("detail: a b c"));
}

#[test]
fn status_lists_every_machines_update_and_warns_without_failing() {
    let home = tempfile::tempdir().unwrap();
    let s = spec(Manager::Launchd, home.path());
    for r in render(&s) {
        write_file(&r.path, &r.content).unwrap();
    }
    write_state(
        home.path(),
        &UpdateState {
            last: Some(UpdateRun {
                at: NOW - 60,
                result: "current".into(),
                detail: "d".into(),
            }),
            ..UpdateState::default()
        },
    )
    .unwrap();
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .installed("1.3.0")
        .answer("launchctl print gui", true, "state = running")
        .answer("curl -fsS -m", true, &latest("1.3.0"));
    with_fake!(fake, Manager::Launchd, false, h);
    let fleet_of = |list: String| -> HubCheck {
        *fake.records.borrow_mut() = list;
        let r = status(&h, &s, true, RELEASE_BASE);
        assert!(r.ok, "another machine never fails this one: {:?}", r.checks);
        r.checks
            .into_iter()
            .find(|c| c.name == "fleet_updates")
            .unwrap()
    };
    let fresh = fleet_of(records(&[
        rec("a/1", "m1", "current", NOW - 60, false),
        rec("a/2", "m2", "updated", NOW - 120, false),
    ]));
    assert_eq!(fresh.level, Level::Pass, "{fresh:?}");
    assert!(fresh
        .detail
        .contains("m1 current serving 1.3.0 installed 1.3.0 (60s ago)"));
    assert!(fresh.detail.contains("m2 updated"));
    for (list, name) in [
        (rec("a/3", "m3", "rolled_back", NOW - 60, false), "m3"),
        (
            rec("a/4", "m4", "current", NOW - LEASE_SECONDS - 1, false),
            "m4",
        ),
        (rec("a/5", "m5", "", NOW - 60, false), "m5"),
    ] {
        let c = fleet_of(records(&[
            rec("a/1", "m1", "current", NOW - 60, false),
            list,
        ]));
        assert_eq!(c.level, Level::Warn, "{name}");
        assert!(
            c.detail.ends_with(&format!("look at {name}")),
            "{}",
            c.detail
        );
        assert!(c.remedy.is_some());
    }
    assert!(fleet_of(records(&[rec("a/5", "m5", "", NOW, false)]))
        .detail
        .contains("m5 unknown"));
    let none = fleet_of(records(&[]));
    assert_eq!(none.level, Level::Warn);
    assert!(none.detail.contains("no hub has broadcast"));
    let off = fleet_of("{\"active\":false}".into());
    assert_eq!(off.level, Level::Warn);
    assert!(off.detail.contains("answers no records"));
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
    let s = spec(Manager::Launchd, home.path());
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

    // written as rendered but not loaded
    for r in &units {
        write_file(&r.path, &r.content).unwrap();
    }
    let fake = Fake::new();
    fake.serving(Some("1.3.0"))
        .answer("launchctl print gui", false, "");
    with_fake!(fake, Manager::Launchd, false, h);
    let unloaded = fleet::doctor_check(&h, &s, true).unwrap();
    assert!(unloaded.detail.contains("is not loaded or disabled"));

    let fake = Fake::new();
    with_fake!(fake, Manager::Unsupported, false, h);
    let other = fleet::doctor_check(&h, &spec(Manager::Unsupported, home.path()), true).unwrap();
    assert!(other.detail.contains("neither launchd nor systemd"));
}
