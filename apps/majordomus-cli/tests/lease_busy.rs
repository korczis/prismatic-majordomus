//! A busy server is not a dead one: the election waits for a live server that is slow to
//! answer instead of taking its lease over.
//!
//! On 2026-09-15 ten MCP clients attached at once to the server a shell entry had started
//! (test/cases/192). Nine were bridged to it; the tenth probed while the server was
//! answering the other nine, heard nothing within the probe's timeout, called the lease
//! stale, took it over and started a second server for one checkout. These tests hold the
//! three sides of the distinction with a stand-in server whose answers they control.

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::Fixture;
use majordomus_cli::lease::{self, Role, Timings, BUSY_GRACE, PROBE_TIMEOUT};
use majordomus_cli::policy::ServerPolicy;
use majordomus_cli::Repository;

/// A stand-in for the checkout's server: every connection is read, then held silent for
/// `silence` before it is answered — or never answered, when `silence` is `None`. Only the
/// first `slow` connections are held; the rest are answered at once. Every path is answered
/// with one document that is both its liveness answer and its index.
fn stand_in(root: &Path, slow: usize, silence: Option<Duration>) -> String {
    stand_in_holding(root, slow, silence, None)
}

/// [`stand_in`], answering that it holds the lease whose token is `token`, by its digest.
fn stand_in_holding(
    root: &Path,
    slow: usize,
    silence: Option<Duration>,
    token: Option<&str>,
) -> String {
    let mut body = serde_json::json!({
        "alive": true,
        "name": "majordomus",
        "repository_id": majordomus_cli::repository::identity(root),
        lease::LEASEHOLDER_KEY: true,
    });
    if let Some(token) = token {
        body["lease_digest"] = serde_json::json!(lease::token_digest(token));
    }
    serve(slow, silence, body)
}

/// A server that answers every request with `body`, held as [`stand_in`] says.
fn serve(slow: usize, silence: Option<Duration>, body: serde_json::Value) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free loopback port");
    let url = format!("http://{}", listener.local_addr().unwrap());
    let body = body.to_string();
    let seen = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let n = seen.fetch_add(1, Ordering::SeqCst);
            let body = body.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if n < slow {
                    match silence {
                        Some(d) => std::thread::sleep(d),
                        None => loop {
                            std::thread::sleep(Duration::from_secs(60));
                        },
                    }
                }
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            });
        }
    });
    url
}

/// Publish a lease naming `url`, held by the process `pid`.
fn publish(repo: &Repository, url: &str, pid: u32) {
    publish_as(repo, url, pid, "stand-in");
}

/// [`publish`], under a token of the caller's choosing.
fn publish_as(repo: &Repository, url: &str, pid: u32, token: &str) {
    let path = lease::lease_path(repo);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::json!({
            "schema": lease::SCHEMA,
            "pid": pid,
            "token": token,
            "root": repo.root(),
            "url": url,
            "started_at": "2026-09-15T00:00:00Z",
            "version": majordomus_cli::VERSION,
        })
        .to_string(),
    )
    .unwrap();
}

#[test]
fn a_live_server_slow_to_answer_is_attached_to_not_taken_over() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    // the first probe hears nothing within the timeout; the server answers the next one
    let url = stand_in(repo.root(), 1, Some(PROBE_TIMEOUT + Duration::from_secs(1)));
    publish(&repo, &url, std::process::id());
    match lease::elect(&repo).expect("the election decides") {
        Role::Peer { url: found } => {
            assert_eq!(found, url, "attached to the server that holds the lease")
        }
        Role::Server(mine) => {
            mine.release();
            panic!("a live server that was slow to answer had its lease taken over");
        }
    }
}

#[test]
fn a_silent_server_whose_process_is_gone_is_taken_over_at_once() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let url = stand_in(repo.root(), usize::MAX, None);
    // a pid that cannot be a live process of this host
    publish(&repo, &url, i32::MAX as u32);
    let started = Instant::now();
    match lease::elect(&repo).expect("the election decides") {
        Role::Server(mine) => {
            assert!(
                started.elapsed() < BUSY_GRACE,
                "a dead owner was waited on like a busy one: {:?}",
                started.elapsed()
            );
            mine.release();
        }
        Role::Peer { url } => panic!("attached to a silent server whose process is gone: {url}"),
    }
}

#[test]
fn a_live_server_that_stays_silent_loses_its_lease_after_the_grace() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let url = stand_in(repo.root(), usize::MAX, None);
    publish(&repo, &url, std::process::id());
    let started = Instant::now();
    match lease::elect(&repo).expect("the election decides within its own bound") {
        Role::Server(mine) => {
            assert!(
                started.elapsed() >= BUSY_GRACE,
                "a live server was taken over before the grace: {:?}",
                started.elapsed()
            );
            mine.release();
        }
        Role::Peer { url } => panic!("attached to a server that never answers: {url}"),
    }
}

#[test]
fn a_lease_the_starting_process_already_judged_is_taken_over_without_a_second_wait() {
    // `serve ensure` waited out the busy grace on this lease before it started a server, and
    // told that server which lease it judged. Waiting on it again would only double the time
    // a wedged owner holds the checkout.
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let url = stand_in(repo.root(), usize::MAX, None);
    // a token of this test alone: every other lease in this binary is "stand-in", and still
    // gets its whole wait while this variable is set
    publish_as(&repo, &url, std::process::id(), "judged-by-the-starter");
    std::env::set_var(lease::JUDGED_STALE_ENV, "judged-by-the-starter");
    let started = Instant::now();
    match lease::elect(&repo).expect("the election decides") {
        Role::Server(mine) => {
            assert!(
                started.elapsed() < BUSY_GRACE,
                "a lease already judged was waited on a second time: {:?}",
                started.elapsed()
            );
            mine.release();
        }
        Role::Peer { url } => panic!("attached to a server that never answers: {url}"),
    }
}

#[test]
fn a_patient_probe_outlasts_a_live_owner_that_answers_late() {
    let f = Fixture::new();
    let root = f.root();
    // the first probe hears nothing within its timeout; the owner answers the next one
    let url = stand_in(&root, 1, Some(PROBE_TIMEOUT + Duration::from_secs(1)));
    assert!(
        lease::probe_patiently(&url, &root, std::process::id(), None, BUSY_GRACE),
        "a live owner that answered late was judged gone"
    );
}

#[test]
fn a_patient_probe_spends_no_patience_on_a_dead_owner_or_without_any() {
    let f = Fixture::new();
    let root = f.root();
    let url = stand_in(&root, usize::MAX, None);
    let bound = PROBE_TIMEOUT + Duration::from_secs(2);
    // a pid that cannot be a live process of this host: one probe, then the verdict
    let t0 = Instant::now();
    assert!(!lease::probe_patiently(
        &url,
        &root,
        i32::MAX as u32,
        None,
        BUSY_GRACE
    ));
    assert!(
        t0.elapsed() < bound,
        "a dead owner was waited on: {:?}",
        t0.elapsed()
    );
    // a live owner, but no patience to give (`ensure --wait 0`): one probe as well
    let t0 = Instant::now();
    assert!(!lease::probe_patiently(
        &url,
        &root,
        std::process::id(),
        None,
        Duration::ZERO
    ));
    assert!(
        t0.elapsed() < bound,
        "zero patience waited: {:?}",
        t0.elapsed()
    );
}

#[test]
fn a_patient_probe_of_a_wedged_live_owner_is_bounded() {
    let f = Fixture::new();
    let root = f.root();
    let url = stand_in(&root, usize::MAX, None);
    let patience = Duration::from_secs(3);
    let t0 = Instant::now();
    assert!(!lease::probe_patiently(
        &url,
        &root,
        std::process::id(),
        None,
        patience
    ));
    let took = t0.elapsed();
    assert!(took >= patience, "gave up before its patience: {took:?}");
    // the last attempt may start just before the bound, and each attempt is one probe
    assert!(
        took < patience + 2 * (PROBE_TIMEOUT + Duration::from_secs(1)),
        "waited past its patience: {took:?}"
    );
}

/// The probe asks the liveness route and compares the lease token's digest: a process that
/// answers for the same checkout while holding another lease is not the leaseholder, and
/// its lease is taken over instead of joined (I2700).
#[test]
fn probe_compares_the_token() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let root = repo.root();
    // the leaseholder: it answers the digest of the token the lease names
    let holder = stand_in_holding(root, 0, None, Some("the-lease"));
    assert!(lease::probe(&holder, root, Some("the-lease")));
    // another process of the same checkout, holding another lease
    let other = stand_in_holding(root, 0, None, Some("another-lease"));
    assert!(
        !lease::probe(&other, root, Some("the-lease")),
        "a server holding another lease token was taken for the leaseholder"
    );
    assert!(
        lease::probe_reply(&other, root, Some("the-lease"), PROBE_TIMEOUT).is_none(),
        "probe_reply judges as probe does"
    );
    assert!(
        lease::probe_reply(&holder, root, Some("the-lease"), PROBE_TIMEOUT).is_some(),
        "the leaseholder's index is kept"
    );
    // the election: a live lease answered by another lease's holder is not joined
    publish_as(&repo, &other, std::process::id(), "the-lease");
    match lease::elect(&repo).expect("the election decides") {
        Role::Server(mine) => mine.release(),
        Role::Peer { url } => panic!("joined a server that holds another lease: {url}"),
    }
}

/// A server of an older release: its liveness route answers `live` (`None`: not found), and
/// its index answers `index`, each by the path the request asks.
fn older_server(live: Option<serde_json::Value>, index: serde_json::Value) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free loopback port");
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body) = match (path.as_str(), &live) {
                ("/", _) if index.is_null() => ("404 Not Found", "{}".to_string()),
                ("/", _) => ("200 OK", index.to_string()),
                (_, Some(live)) => ("200 OK", live.to_string()),
                (_, None) => ("404 Not Found", "{}".to_string()),
            };
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    url
}

/// A server too old to name its checkout on the liveness route is judged by its index, as
/// it always was: a liveness answer without `repository_id`, or no liveness route at all,
/// sends the probe to `GET /`, whose verdict stands (I2700).
#[test]
fn an_older_server_is_judged_by_its_index() {
    let f = Fixture::new();
    let root = f.root();
    let index = |root_id: String, leaseholder: bool| {
        serde_json::json!({
            "name": "majordomus",
            "repository_id": root_id,
            lease::LEASEHOLDER_KEY: leaseholder,
            "surfaces": [],
        })
    };
    let ours = majordomus_cli::repository::identity(&root);
    let old_live = serde_json::json!({ "alive": true, "version": "0.30.0" });
    for live in [Some(old_live.clone()), None] {
        let url = older_server(live.clone(), index(ours.clone(), true));
        assert!(
            lease::probe(&url, &root, Some("the-lease")),
            "an older server of this checkout is accepted by its index ({live:?})"
        );
        let reply = lease::probe_reply(&url, &root, Some("the-lease"), PROBE_TIMEOUT)
            .expect("its index is kept");
        assert_eq!(reply["surfaces"], serde_json::json!([]));
        let gone = older_server(live.clone(), index(ours.clone(), false));
        assert!(
            !lease::probe(&gone, &root, None),
            "an older server whose lease was taken is refused by its index ({live:?})"
        );
        let foreign = older_server(live.clone(), index("another-checkout".into(), true));
        assert!(!lease::probe(&foreign, &root, None));
        // something that answers neither route is no server of this checkout
        let nothing = older_server(live, serde_json::Value::Null);
        assert!(!lease::probe(&nothing, &root, None));
        assert!(lease::probe_reply(&nothing, &root, None, PROBE_TIMEOUT).is_none());
    }
}

#[test]
fn every_declared_timing_is_the_one_a_contest_is_judged_by() {
    assert_eq!(
        Timings::from_policy(&ServerPolicy::default()),
        Timings::default(),
        "a policy that declares nothing keeps every compiled value"
    );
    assert_eq!(Timings::default().busy_grace, BUSY_GRACE);
    let declared = ServerPolicy {
        probe_timeout_seconds: Some(3),
        bind_grace_seconds: Some(4),
        join_timeout_seconds: Some(5),
        busy_grace_seconds: Some(6),
        read_deadline_seconds: Some(7),
        idle_seconds: Some(8),
    };
    assert_eq!(
        Timings::from_policy(&declared),
        Timings {
            probe_timeout: Duration::from_secs(3),
            bind_grace: Duration::from_secs(4),
            join_timeout: Duration::from_secs(5),
            busy_grace: Duration::from_secs(6),
            read_deadline: Duration::from_secs(7),
            idle: Duration::from_secs(8),
        }
    );
}

/// A server whose liveness route answers as this checkout's leaseholder and whose index
/// cannot be read keeps the probe's yes, and `probe_reply` has no index to hand on (I2700).
#[test]
fn a_leaseholder_whose_index_is_not_served_gives_no_reply() {
    let f = Fixture::new();
    let root = f.root();
    let live = serde_json::json!({
        "alive": true,
        "repository_id": majordomus_cli::repository::identity(&root),
        lease::LEASEHOLDER_KEY: true,
    });
    let url = older_server(Some(live), serde_json::Value::Null);
    assert!(
        lease::probe(&url, &root, None),
        "the liveness route says yes"
    );
    assert!(
        lease::probe_reply(&url, &root, None, PROBE_TIMEOUT).is_none(),
        "no index is there to keep"
    );
}

/// A server that answers its liveness route as an older release does, and is gone before
/// its index is asked, is no server of this checkout: a refused connection is a no, never a
/// silence the election waits out (I2700).
#[test]
fn a_server_gone_before_its_index_is_asked_is_not_ours() {
    let f = Fixture::new();
    let root = f.root();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free loopback port");
    let url = format!("http://{}", listener.local_addr().unwrap());
    let answered = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the liveness request");
        // nothing listens once the liveness route has been asked
        drop(listener);
        let mut buf = [0u8; 2048];
        let _ = stream.read(&mut buf);
        let body = serde_json::json!({ "alive": true, "version": "0.30.0" }).to_string();
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
    });
    assert!(!lease::probe(&url, &root, None));
    answered.join().expect("the stand-in answered");
}

/// The server a lease names is the one serving the checkout when it answers as the holder of
/// that lease, and only then: the same server under a lease with another token is not (I2700).
#[test]
fn serving_names_the_server_that_answers_for_its_lease() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let url = stand_in_holding(repo.root(), 0, None, Some("the-lease"));
    publish_as(&repo, &url, std::process::id(), "the-lease");
    assert_eq!(lease::serving(&repo).as_deref(), Some(url.as_str()));
    publish_as(&repo, &url, std::process::id(), "another-lease");
    assert_eq!(lease::serving(&repo), None);
}

/// A lease whose owner is still binding names no address, so nothing serves the checkout
/// that a caller could ask.
#[test]
fn a_lease_without_an_address_is_served_by_nobody() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).expect("the fixture is a repository");
    let path = lease::lease_path(&repo);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::json!({
            "schema": lease::SCHEMA,
            "pid": std::process::id(),
            "token": "binding",
            "root": repo.root(),
            "url": null,
            "started_at": "2026-09-15T00:00:00Z",
            "version": majordomus_cli::VERSION,
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(lease::serving(&repo), None);
}
