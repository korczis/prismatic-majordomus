//! The server's lifecycle as a person or a hook converges on it: `serve ensure` starts one
//! server and finds it the next time, three at once start one process and share it, a start
//! in progress holds another off while a dead one does not, a stale lease and a killed
//! server are both recovered, an idle server ends by itself after the idle time it was given
//! or the one its policy declares, a taken port is not a failure,
//! `serve stop` ends the server this checkout's lease names and leaves another checkout's
//! alone.

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use common::{dist_share, Fixture, BIN};
use majordomus_cli::lease::LeaseFile;
use serde_json::Value;

/// Run the executable in `cwd` with the distribution's share, capturing everything.
fn mj(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = common::majordomus()
        .args(args)
        .current_dir(cwd)
        .env("MAJORDOMUS_SHARE", dist_share())
        .env("MAJORDOMUS_LOG", "info")
        .output()
        .expect("run majordomus");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn ensure(cwd: &Path, extra: &[&str]) -> (i32, Value, String) {
    let mut args = vec!["serve", "ensure", "--format", "json", "--wait", "40"];
    args.extend_from_slice(extra);
    let (code, out, err) = mj(cwd, &args);
    let v: Value = serde_json::from_str(&out)
        .unwrap_or_else(|e| panic!("ensure printed no JSON ({e}): {out}\nstderr: {err}"));
    (code, v, err)
}

fn lease_path(f: &Fixture) -> std::path::PathBuf {
    f.path(".ai/local/state/mcp/server.json")
}

fn get(url: &str, target: &str) -> Option<(u16, String)> {
    let address = url.strip_prefix("http://")?;
    let mut stream =
        TcpStream::connect_timeout(&address.parse().ok()?, Duration::from_secs(2)).ok()?;
    stream
        .write_all(
            format!("GET {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((status, body.to_string()))
}

/// What answers at `url` as the server `pid`, or `None` when nothing does: nothing answers
/// there, or something else does (another test's server given the freed port, or not a server
/// of ours at all). Asked of the server itself, at /api/v1/server (I3099).
fn still_answers_as(url: &str, pid: u64) -> Option<String> {
    let (_, body) = get(url, "/api/v1/server")?;
    let answered = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|s| s["this_process"]["pid"].as_u64());
    (answered == Some(pid)).then(|| format!("pid {pid} still answers at {url}"))
}

/// A one-shot HTTP server on a free port that answers `answers` requests with `body`; its
/// address, as a URL.
fn answering(body: &'static str, answers: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().take(answers).flatten() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

#[test]
fn a_stopped_servers_address_answered_by_another_server_is_closed_for_it() {
    // 2026-10-21, master run 39565286918: the stopped server was gone and its freed port
    // answered as another test's server; the old check read that as the stopped one (I3099)
    let other = answering(r#"{"this_process":{"pid":4242}}"#, 1);
    assert_eq!(
        still_answers_as(&other, 77),
        None,
        "another pid at the address is not it"
    );
    let same = answering(r#"{"this_process":{"pid":77}}"#, 1);
    assert_eq!(
        still_answers_as(&same, 77),
        Some(format!("pid 77 still answers at {same}")),
        "the same pid still answering is named"
    );
    let not_ours = answering("not json", 1);
    assert_eq!(
        still_answers_as(&not_ours, 77),
        None,
        "something that is not our server"
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    assert_eq!(still_answers_as(&closed, 77), None, "nothing answers");
}

/// Whether `pid` is a live process, asked of the system rather than of any port.
fn process_alive(pid: u64) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// [`wait_until`], with a failure that says what was last seen rather than only that the
/// bound ran out: `ok` returns `Err(what it saw)` while the condition does not hold.
fn wait_until_or(what: &str, timeout: Duration, mut ok: impl FnMut() -> Result<(), String>) {
    let deadline = Instant::now() + timeout;
    let mut last = String::from("nothing was observed");
    while Instant::now() < deadline {
        match ok() {
            Ok(()) => return,
            Err(seen) => last = seen,
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} did not happen within {timeout:?}: {last}");
}

fn wait_until(what: &str, timeout: Duration, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} did not happen within {timeout:?}");
}

#[test]
fn ensure_starts_one_server_finds_it_the_next_time_and_stop_ends_it() {
    let f = Fixture::new();
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    assert_eq!(a["started"], true, "the first call is what started it");
    let url = a["url"].as_str().expect("an address").to_string();
    let pid = a["pid"].as_u64().expect("a pid");
    assert_eq!(a["version"], majordomus_cli::VERSION);
    match LeaseFile::read(&lease_path(&f)) {
        LeaseFile::Document(d) => {
            assert_eq!(d.url.as_deref(), Some(url.as_str()));
            assert_eq!(u64::from(d.pid), pid);
        }
        other => panic!("no lease after ensure: {other:?}"),
    }
    assert!(
        f.path(".ai/local/state/mcp/server.log").is_file(),
        "the started server logs beside the lease"
    );

    // the second call starts nothing and answers the same server
    let (code, b, _) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0);
    assert_eq!(b["standing"], "ready");
    assert_eq!(b["started"], false, "nothing to start: {b}");
    assert_eq!(b["url"], url);
    assert_eq!(b["pid"], pid);

    // the server answers its own status with the lease it holds
    let (status, body) = get(&url, "/api/v1/server").expect("the server answers");
    assert_eq!(status, 200);
    let s: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(s["standing"], "ready");
    assert_eq!(s["this_process"]["pid"], pid);
    assert_eq!(s["this_process"]["url"], url);

    // the command line agrees, from outside the server
    let (code, out, err) = mj(&f.root(), &["serve", "status"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("standing   ready"), "{out}");
    assert!(out.contains("<- this checkout"), "{out}");

    // stop: the lease goes, the process is gone, and the server no longer answers
    let (code, out, err) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.starts_with("stopped "), "{out}");
    assert_eq!(LeaseFile::read(&lease_path(&f)), LeaseFile::Absent);
    // "stopped" is printed only once the process has exited, so that is asserted outright
    assert!(
        !process_alive(pid),
        "serve stop said {out:?} while pid {pid} is still running"
    );
    // What the address answers next is not proof either way: the tests of this binary run at
    // once, and another one's server may be given the freed port within the second. On
    // 2026-10-21 (master run 39565286918, a loaded runner) "the port closes" failed after 5s
    // with the stopped process provably gone (I3099). So the server is asked who it is.
    wait_until_or(
        "the stopped server's address stops answering as it",
        Duration::from_secs(5),
        || match still_answers_as(&url, pid) {
            Some(seen) => Err(seen),
            None => Ok(()),
        },
    );
    let (code, out, _) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0);
    assert!(out.contains("nothing to stop"), "{out}");
}

#[test]
fn three_ensures_at_once_share_one_server() {
    let f = Fixture::new();
    let root = f.root();
    let handles: Vec<_> = (0..3)
        .map(|_| {
            let root = root.clone();
            std::thread::spawn(move || ensure(&root, &["--idle", "120"]))
        })
        .collect();
    let answers: Vec<(i32, Value, String)> =
        handles.into_iter().map(|h| h.join().unwrap()).collect();
    for (code, v, err) in &answers {
        assert_eq!(*code, 0, "{v}\n{err}");
        assert_eq!(v["standing"], "ready", "{v}");
    }
    let urls: std::collections::BTreeSet<&str> = answers
        .iter()
        .map(|(_, v, _)| v["url"].as_str().unwrap())
        .collect();
    assert_eq!(urls.len(), 1, "one server, whoever started it: {urls:?}");
    let pids: std::collections::BTreeSet<u64> = answers
        .iter()
        .map(|(_, v, _)| v["pid"].as_u64().unwrap())
        .collect();
    assert_eq!(pids.len(), 1, "one pid: {pids:?}");
    let (_, s) = get(urls.iter().next().unwrap(), "/api/v1/server").unwrap();
    let s: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(s["servers"].as_array().unwrap().len(), 1);
    // One call started a process; the other two waited for its lease. Before the start
    // claim each of the three started its own, and a loser that reached the election after
    // `stop` below became a second server of a stopped checkout.
    let started = answers
        .iter()
        .filter(|(_, v, _)| v["started"] == true)
        .count();
    assert_eq!(started, 1, "exactly one call starts a process: {answers:?}");
    assert!(
        !f.path(".ai/local/state/mcp/server.spawn").exists(),
        "the started process released its claim once it had elected"
    );
    // Two of the three lost the election and may still be waiting in it, ready to take the
    // lease the instant this stop frees it. That used to fail here — `stop` waited for the
    // path to be absent and never saw it absent — and the wait was raised to sixty seconds
    // on the theory that the runner was merely slow. It was not: the stop waited out the
    // whole bound either way, which is what proved the theory wrong. `stop` now waits for
    // the lease it read rather than for the path, so the default bound is honest again.
    let (code, out, err) = mj(&root, &["serve", "stop"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.starts_with("stopped "), "{out}");
    // a stopped checkout stays stopped: no process of this executable serves it any more
    wait_until(
        "every server of the checkout ends",
        Duration::from_secs(10),
        || server_processes(&root) == 0,
    );
    assert_eq!(LeaseFile::read(&lease_path(&f)), LeaseFile::Absent);
}

/// How many processes of this executable are serving the checkout at `root`, read from the
/// process table by the arguments `ensure` starts them with — never by name alone, because
/// other servers of other checkouts run on the same machine.
fn server_processes(root: &Path) -> usize {
    let out = Command::new("ps")
        .args(["-Ao", "command="])
        .output()
        .expect("ps");
    let needle = format!("{BIN} serve --repo {}", root.display());
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.starts_with(&needle))
        .count()
}

#[test]
fn a_start_in_progress_holds_another_start_off_and_a_dead_one_does_not() {
    let f = Fixture::new();
    let claim = f.path(".ai/local/state/mcp/server.spawn");
    std::fs::create_dir_all(claim.parent().unwrap()).unwrap();

    // a claim naming a live process (this one) is a start somebody else is making: this
    // call starts nothing, and says the server is not there yet
    std::fs::write(&claim, std::process::id().to_string()).unwrap();
    let (code, a, err) = ensure_waiting(&f.root(), 1);
    assert_eq!(code, 10, "{a}\n{err}");
    assert_eq!(
        a["started"], false,
        "a start in progress is not repeated: {a}"
    );
    assert_eq!(LeaseFile::read(&lease_path(&f)), LeaseFile::Absent);
    assert_eq!(server_processes(&f.root()), 0, "no process was started");

    // a claim naming a process that has ended describes nothing: it is taken over
    let mut gone = Command::new("true").spawn().unwrap();
    let dead = gone.id();
    gone.wait().unwrap();
    std::fs::write(&claim, dead.to_string()).unwrap();
    let (code, b, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{b}\n{err}");
    assert_eq!(b["standing"], "ready");
    assert_eq!(
        b["started"], true,
        "the abandoned claim was taken over: {b}"
    );
    assert!(!claim.exists(), "the new server released its own claim");
    let (code, _, _) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0);
}

/// `serve stop` ends the server the lease named, and says so even when the path it freed is
/// taken again in the same instant.
///
/// That is not a contrived case. `serve ensure`, run by three shells at once, starts three
/// `serve` processes; two of them lose the election and wait in it, polling the lease every
/// hundred milliseconds, for as long as twenty seconds. A `serve stop` that lands in that
/// window frees the path and a loser creates it again under a token of its own within
/// milliseconds — so a `stop` that waits for the *path* to be absent waits out its whole
/// bound and reports a server that would not stop, of a server that stopped at once. This is
/// `three_ensures_at_once_share_one_server` failing on a loaded Linux runner, where three
/// spawns of an executable that closes sixty-five thousand descriptors between fork and exec
/// leave the losers far enough behind to still be electing when the stop arrives. What the
/// competitor is, is not what this asserts: the fixture writes a foreign lease into the path
/// the moment it is freed, because the timing then belongs to the test rather than to luck.
#[test]
fn stop_answers_for_the_server_it_named_even_when_the_lease_is_taken_again_at_once() {
    let f = Fixture::new();
    let lease = lease_path(&f);
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    let pid = a["pid"].as_u64().expect("a pid");

    // a competitor that takes the path the instant the signalled server frees it, and holds
    // it: what a `serve` still in the election does, without that process's own timing
    let foreign = format!(
        r#"{{"schema":"majordomus-mcp-lease/v1","pid":1,"token":"another-process","root":"{}","url":"http://127.0.0.1:1","started_at":"2026-09-10T00:00:00Z","version":"{}"}}"#,
        f.root().display(),
        majordomus_cli::VERSION
    );
    let path = lease.clone();
    let taker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if !path.exists() {
                // from here the path is never absent again: the signalled server's own
                // handler may still unlink once, so it is rewritten until `stop` has read it
                let hold = Instant::now() + Duration::from_secs(3);
                while Instant::now() < hold {
                    let _ = std::fs::write(&path, &foreign);
                    std::thread::sleep(Duration::from_millis(1));
                }
                return true;
            }
            std::hint::spin_loop();
        }
        false
    });

    let (code, out, err) = mj(&f.root(), &["serve", "stop", "--wait", "10"]);
    assert_eq!(code, 0, "stdout: {out}\nstderr: {err}");
    assert!(out.starts_with("stopped "), "{out}");
    assert!(
        out.contains(&format!("pid {pid}")),
        "it names the server it ended: {out}"
    );
    assert!(taker.join().unwrap(), "the path was freed and taken again");
    let _ = std::fs::remove_file(&lease);
}

/// A server stops on `serve stop` however it was started, and only the server that held the
/// lease removes it (I2128). `ensure` always starts one with an idle bound and no pipe; the
/// two other ways a server waits — reading a parent's pipe, and running until it is stopped —
/// answer the same signal, and are started here by hand.
#[test]
fn a_server_stops_on_a_signal_whether_it_reads_a_pipe_or_runs_unbounded() {
    use std::process::Stdio;
    for piped in [true, false] {
        let f = Fixture::new();
        let mut child = common::majordomus()
            .args(["serve", "--port", "0"])
            .current_dir(f.root())
            .env("MAJORDOMUS_SHARE", dist_share())
            .stdin(if piped { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn serve");
        // the pipe stays open on this side; the child is reaped the moment it ends, as a
        // parent shell or launcher would, because `serve stop` reads an unreaped child as a
        // process still running
        let pipe = child.stdin.take();
        let ended = std::thread::spawn(move || child.wait().expect("wait for serve"));
        let lease = lease_path(&f);
        wait_until(
            "the server publishes its address",
            Duration::from_secs(30),
            || matches!(LeaseFile::read(&lease), LeaseFile::Document(d) if d.url.is_some()),
        );
        let (code, out, err) = mj(&f.root(), &["serve", "stop", "--wait", "10"]);
        assert_eq!(code, 0, "piped={piped}: {out}{err}");
        assert!(out.starts_with("stopped "), "piped={piped}: {out}");
        ended.join().expect("the server ended");
        assert!(
            !lease.exists(),
            "piped={piped}: the server that held the lease removed it"
        );
        // the pipe was still open: it was the signal, not stdin closing, that ended it
        drop(pipe);
    }
}

/// `serve ensure` bounded by `wait` seconds, for a call that is expected not to converge.
fn ensure_waiting(cwd: &Path, wait: u64) -> (i32, Value, String) {
    let wait = wait.to_string();
    let (code, out, err) = mj(
        cwd,
        &[
            "serve", "ensure", "--format", "json", "--idle", "120", "--wait", &wait,
        ],
    );
    let v: Value = serde_json::from_str(&out)
        .unwrap_or_else(|e| panic!("ensure printed no JSON ({e}): {out}\nstderr: {err}"));
    (code, v, err)
}

#[test]
fn a_stale_lease_and_a_killed_server_are_both_recovered() {
    let f = Fixture::new();
    let lease = lease_path(&f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        format!(
            r#"{{"schema":"majordomus-mcp-lease/v1","pid":1,"token":"gone","root":"{}","url":"http://127.0.0.1:1","started_at":"2026-09-10T00:00:00Z","version":"{}"}}"#,
            f.root().display(),
            majordomus_cli::VERSION
        ),
    )
    .unwrap();
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready");
    assert_eq!(a["started"], true, "the stale lease was taken over: {a}");
    let pid = a["pid"].as_u64().unwrap();
    assert_ne!(pid, 1);
    let url = a["url"].as_str().unwrap().to_string();

    // the server dies without cleaning up: the lease is left behind, stale
    let killed = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    wait_until(
        "the killed server stops answering",
        Duration::from_secs(5),
        || get(&url, "/").is_none(),
    );
    assert!(
        matches!(LeaseFile::read(&lease), LeaseFile::Document(_)),
        "SIGKILL leaves the lease behind"
    );
    let (code, out, _) = mj(&f.root(), &["serve", "status"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("standing   stale"), "{out}");

    // the next ensure recovers: a new server, a new pid, the lease rewritten
    let (code, b, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{b}\n{err}");
    assert_eq!(b["standing"], "ready");
    assert_eq!(b["started"], true);
    assert_ne!(b["pid"].as_u64().unwrap(), pid);
    let (code, _, _) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0);
}

#[test]
fn a_live_owner_that_answers_late_keeps_its_lease() {
    // The race that failed CI: a probe timing out against a live but slow owner must not
    // hand its lease to a second server. This owner is slow for its first two requests —
    // past one probe's timeout — and answers at once after that, the way a server under
    // load catches up; the patience a live owner gets must outlast that.
    let f = Fixture::new();
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow_url = format!("http://{}", slow.local_addr().unwrap());
    let body = serde_json::json!({
        "name": "majordomus",
        "repository_id": majordomus_cli::repository::identity(&f.root()),
    })
    .to_string();
    let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in slow.incoming() {
            let Ok(mut s) = stream else { continue };
            let body = body.clone();
            let nth = served.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::spawn(move || {
                let mut request = [0u8; 4096];
                let _ = s.read(&mut request);
                if nth < 2 {
                    std::thread::sleep(Duration::from_secs(3));
                }
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            });
        }
    });
    let lease = lease_path(&f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        format!(
            r#"{{"schema":"majordomus-mcp-lease/v1","pid":{},"token":"late","root":"{}","url":"{}","started_at":"2026-09-10T00:00:00Z","version":"{}"}}"#,
            std::process::id(),
            f.root().display(),
            slow_url,
            majordomus_cli::VERSION
        ),
    )
    .unwrap();
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    assert_eq!(
        a["started"], false,
        "a live owner that answers late is not replaced: {a}"
    );
    assert_eq!(a["url"].as_str().unwrap(), slow_url, "{a}");
    assert!(
        matches!(LeaseFile::read(&lease), LeaseFile::Document(d) if d.url.as_deref() == Some(slow_url.as_str())),
        "the lease still names the slow owner: nothing took it over"
    );
    // never `serve stop` here: the lease names this test process, and stop signals its pid
    std::fs::remove_file(&lease).unwrap();
}

#[test]
fn a_live_owner_that_never_answers_is_still_taken_over() {
    // The patience a slow owner gets is bounded: a lease naming a live process whose address
    // accepts a connection and never answers is a ghost, and the next ensure must replace it
    // rather than wait on it forever.
    let f = Fixture::new();
    let wedged = TcpListener::bind("127.0.0.1:0").unwrap();
    let wedged_url = format!("http://{}", wedged.local_addr().unwrap());
    let lease = lease_path(&f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        format!(
            r#"{{"schema":"majordomus-mcp-lease/v1","pid":{},"token":"wedged","root":"{}","url":"{}","started_at":"2026-09-10T00:00:00Z","version":"{}"}}"#,
            std::process::id(),
            f.root().display(),
            wedged_url,
            majordomus_cli::VERSION
        ),
    )
    .unwrap();
    let t0 = Instant::now();
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    let took = t0.elapsed();
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    assert_eq!(a["started"], true, "the wedged owner was taken over: {a}");
    assert_ne!(a["url"].as_str().unwrap(), wedged_url, "{a}");
    assert_ne!(
        a["pid"].as_u64().unwrap(),
        u64::from(std::process::id()),
        "{a}"
    );
    assert!(
        took < Duration::from_secs(40),
        "taken over within ensure's wait, not after it: {took:?}"
    );
    let (code, out, err) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "serve stop: {out}{err}");
    drop(wedged);
}

/// A server that answers for `f`'s checkout, and a lease naming it as started from this very
/// executable at another mtime and size: one serving code that is no longer on disk.
/// Answers the url it serves on.
fn a_server_of_a_replaced_executable(f: &Fixture) -> String {
    let old = TcpListener::bind("127.0.0.1:0").unwrap();
    let old_url = format!("http://{}", old.local_addr().unwrap());
    let body = serde_json::json!({
        "name": "majordomus",
        "repository_id": majordomus_cli::repository::identity(&f.root()),
        "leaseholder": true,
    })
    .to_string();
    std::thread::spawn(move || {
        for stream in old.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = s.read(&mut request);
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let exe = std::fs::canonicalize(BIN).unwrap();
    let lease = lease_path(f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        serde_json::json!({
            "schema": "majordomus-mcp-lease/v1",
            "pid": std::process::id(),
            "token": "replaced",
            "root": f.root(),
            "url": old_url,
            "started_at": "2026-09-10T00:00:00Z",
            "version": majordomus_cli::VERSION,
            "executable": { "path": exe, "mtime": 1, "size": 1 },
        })
        .to_string(),
    )
    .unwrap();
    old_url
}

#[test]
fn a_server_of_this_executable_replaced_on_disk_is_replaced() {
    // The lease names a server that answers for this checkout, started from this very
    // executable — but the file at that path is not the one it loaded (another mtime and
    // size). It is serving code that is no longer on disk: `ensure` starts a server, whose
    // election takes the superseded lease over, and the new one is what stands there.
    let f = Fixture::new();
    let old_url = a_server_of_a_replaced_executable(&f);
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    assert_eq!(
        a["started"], true,
        "the superseded server was replaced: {a}"
    );
    assert_ne!(a["url"].as_str().unwrap(), old_url, "{a}");
    let (code, out, err) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "serve stop: {out}{err}");
}

/// A server of another release, answering for this checkout. The installer puts each release
/// in a directory of its own, so the replaced-on-disk check above never sees an upgrade; the
/// lease here names no executable at all, so that only the version can decide (I2163).
fn a_server_of_release(f: &Fixture, version: &str) -> String {
    let old = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", old.local_addr().unwrap());
    let body = serde_json::json!({
        "name": "majordomus",
        "repository_id": majordomus_cli::repository::identity(&f.root()),
        "leaseholder": true,
        "version": version,
    })
    .to_string();
    std::thread::spawn(move || {
        for stream in old.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = s.read(&mut request);
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let lease = lease_path(f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        serde_json::json!({
            "schema": "majordomus-mcp-lease/v1",
            "pid": std::process::id(),
            "token": format!("release-{version}"),
            "root": f.root(),
            "url": url,
            "started_at": "2026-09-10T00:00:00Z",
            "version": version,
        })
        .to_string(),
    )
    .unwrap();
    url
}

#[test]
fn newer_client_replaces_older_server_test() {
    // An older release serves this checkout from its own directory. This executable is
    // newer: `ensure` starts a server, whose election takes the older lease over, and the new
    // one is what stands there. Before I2163 the older server was "ready" to every new
    // client until it idled out.
    let f = Fixture::new();
    let old_url = a_server_of_release(&f, "0.0.1");
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    assert_eq!(a["started"], true, "the older server was replaced: {a}");
    assert_ne!(a["url"].as_str().unwrap(), old_url, "{a}");
    assert!(
        matches!(LeaseFile::read(&lease_path(&f)), LeaseFile::Document(d) if d.version.as_deref() == Some(majordomus_cli::VERSION)),
        "the lease is this release's"
    );
    let (code, out, err) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "serve stop: {out}{err}");
}

#[test]
fn an_older_client_leaves_a_newer_server_alone_and_says_so() {
    // The other way round: the server is a newer release. This executable does not take it
    // over — a newer server is no worse than one of its own — and says which is older.
    let f = Fixture::new();
    let newer_url = a_server_of_release(&f, "999.0.0");
    let (code, a, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_ne!(code, 0, "an outdated standing is not ready: {a}\n{err}");
    assert_eq!(a["standing"], "outdated", "{a}");
    assert_eq!(
        a["started"], false,
        "nothing replaced the newer server: {a}"
    );
    assert!(
        a.to_string().contains("newer than this executable"),
        "the report says which side is older: {a}"
    );
    assert!(
        matches!(LeaseFile::read(&lease_path(&f)), LeaseFile::Document(d) if d.url.as_deref() == Some(newer_url.as_str())),
        "the lease still names the newer server"
    );
    // never `serve stop` here: the lease names this test process, and stop signals its pid
    std::fs::remove_file(lease_path(&f)).unwrap();
}

#[test]
fn a_replacement_that_cannot_be_started_is_an_error_not_a_ready_server() {
    // The same superseded server, but the replacement cannot be started: its log, beside the
    // lease, is a directory, so the started process would have nowhere to write. `ensure`
    // says so and fails rather than reporting the superseded server as one it converged on,
    // and the lease it could not act on is left as it was.
    let f = Fixture::new();
    let old_url = a_server_of_a_replaced_executable(&f);
    let log = lease_path(&f).with_file_name("server.log");
    std::fs::create_dir_all(&log).unwrap();
    let (code, out, err) = mj(
        &f.root(),
        &["serve", "ensure", "--format", "json", "--wait", "5"],
    );
    assert_ne!(
        code, 0,
        "a server that could not be started was reported: {out}{err}"
    );
    assert!(
        err.contains("server.log"),
        "the refusal names what could not be opened: {err}"
    );
    let lease: Value =
        serde_json::from_str(&std::fs::read_to_string(lease_path(&f)).unwrap()).unwrap();
    assert_eq!(
        lease["url"],
        old_url.as_str(),
        "the lease was left as it was: {lease}"
    );
}

#[test]
fn an_idle_server_ends_by_itself() {
    let f = Fixture::new();
    let (code, a, err) = ensure(&f.root(), &["--idle", "1"]);
    assert_eq!(code, 0, "{a}\n{err}");
    let url = a["url"].as_str().unwrap().to_string();
    wait_until("the idle server ends", Duration::from_secs(15), || {
        LeaseFile::read(&lease_path(&f)) == LeaseFile::Absent
    });
    wait_until("its port closes", Duration::from_secs(5), || {
        get(&url, "/").is_none()
    });
    let (code, out, _) = mj(&f.root(), &["serve", "status"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("standing   absent"), "{out}");
}

/// I2701: the idle life of a server `ensure` starts is declared beside the other server
/// timings (`server.idle_seconds:`), not compiled. Declared at two seconds, a server started
/// without `--idle` stops after about that long rather than after 900; and `--idle` on the
/// command line overrides the declaration, so a server given 120 is still serving well past
/// the declared two.
#[test]
fn idle_timeout_declared_test() {
    let f = Fixture::new();
    f.write(
        ".ai/repo/policy.yaml",
        &format!("{}\nserver:\n  idle_seconds: 2\n", common::POLICY),
    );
    f.commit("declare a short idle timeout");

    // no --idle: the declaration decides
    let (code, a, err) = ensure(&f.root(), &[]);
    assert_eq!(code, 0, "{a}\n{err}");
    let url = a["url"].as_str().unwrap().to_string();
    wait_until(
        "a server started without --idle ends after the declared idle time",
        Duration::from_secs(20),
        || LeaseFile::read(&lease_path(&f)) == LeaseFile::Absent,
    );
    wait_until("its port closes", Duration::from_secs(5), || {
        get(&url, "/").is_none()
    });

    // --idle overrides the declaration
    let (code, b, err) = ensure(&f.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{b}\n{err}");
    let url = b["url"].as_str().unwrap().to_string();
    std::thread::sleep(Duration::from_secs(6));
    assert_ne!(
        LeaseFile::read(&lease_path(&f)),
        LeaseFile::Absent,
        "a server given --idle 120 stopped after the declared 2 s: the command line did not override the declaration"
    );
    assert!(
        get(&url, "/").is_some(),
        "the server given --idle 120 no longer answers"
    );
    let (code, _, err) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "{err}");
}

/// The port in a server's URL.
fn port_of(url: &str) -> u16 {
    url.rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("no port in {url}"))
}

/// I2702: a linked worktree's server asks for the port its checkout derives, so two
/// consecutive starts bind the same address, and two worktrees of one repository ask for
/// different ones — while the primary checkout keeps the documented default.
#[test]
fn stable_port_per_checkout_test() {
    let f = Fixture::new();
    // the layer is in HEAD, so that each worktree checks it out
    f.git(&["add", "-A"]);
    f.git(&["commit", "-q", "--allow-empty", "-m", "the layer"]);
    let parent = f.root().parent().unwrap().to_path_buf();
    let a = parent.join("worktree-a");
    let b = parent.join("worktree-b");
    for (dir, branch) in [(&a, "a"), (&b, "b")] {
        f.git(&["worktree", "add", "-q", "-b", branch, dir.to_str().unwrap()]);
    }
    let derived = |dir: &Path| {
        let repo = majordomus_cli::Repository::discover(dir).expect("a checkout");
        majordomus_cli::cli::checkout_port(repo.root())
    };
    // a primary checkout whose policy declares no port derives one of its own (I5040)
    let primary = derived(&f.root());
    assert_eq!(
        primary,
        majordomus_cli::cli::primary_port(&majordomus_cli::repository::identity(&f.root()))
    );
    assert_ne!(primary, majordomus_cli::cli::DEFAULT_PORT);
    let (pa, pb) = (derived(&a), derived(&b));
    assert_ne!(pa, pb, "two checkouts of one repository ask for one port");
    assert_ne!(pa, majordomus_cli::cli::DEFAULT_PORT);
    assert!(
        pa < majordomus_cli::cli::PRIMARY_PORT_BASE
            && primary >= majordomus_cli::cli::PRIMARY_PORT_BASE
    );

    let mut seen = Vec::new();
    for _ in 0..2 {
        let (code, v, err) = ensure(&a, &["--idle", "120"]);
        assert_eq!(code, 0, "{v}\n{err}");
        seen.push(port_of(v["url"].as_str().unwrap()));
        let (code, out, _) = mj(&a, &["serve", "stop"]);
        assert_eq!(code, 0, "{out}");
    }
    assert_eq!(seen[0], seen[1], "a restart moved the address: {seen:?}");
    assert_eq!(
        seen[0], pa,
        "the server did not ask for its checkout's port first"
    );
    for dir in [&a, &b] {
        f.git(&["worktree", "remove", "--force", dir.to_str().unwrap()]);
    }
}

#[test]
fn ensure_takes_a_free_port_when_the_one_it_asks_for_is_taken() {
    let f = Fixture::new();
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let (code, a, err) = ensure(&f.root(), &["--idle", "120", "--port", &port.to_string()]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready");
    let url = a["url"].as_str().unwrap();
    assert!(
        !url.ends_with(&format!(":{port}")),
        "the taken port was not bound: {url}"
    );
    let (code, _, _) = mj(&f.root(), &["serve", "stop"]);
    assert_eq!(code, 0);
    drop(taken);
}

#[test]
fn stop_leaves_a_server_of_another_checkout_alone() {
    let mine = Fixture::new();
    let other = Fixture::new();
    let (code, a, err) = ensure(&mine.root(), &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    let url = a["url"].as_str().unwrap().to_string();
    let pid = a["pid"].as_u64().unwrap();
    // the other checkout's lease names my server: it answers, but not for that root
    let lease = lease_path(&other);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        format!(
            r#"{{"schema":"majordomus-mcp-lease/v1","pid":{pid},"token":"x","root":"{}","url":"{url}","started_at":"2026-09-10T00:00:00Z","version":"{}"}}"#,
            other.root().display(),
            majordomus_cli::VERSION
        ),
    )
    .unwrap();
    let (code, out, _) = mj(&other.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("does not answer for this checkout"), "{out}");
    assert!(
        get(&url, "/").is_some(),
        "my server is still there after the other checkout's stop"
    );
    let (code, out, _) = mj(&mine.root(), &["serve", "stop"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("stopped "), "{out}");
}

/// A listener on a free loopback port that answers every request with `body`, for as long as
/// the test runs; its port.
fn answering_always(body: String) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

/// The index document another repository's server answers with.
fn elsewhere() -> String {
    r#"{"name":"majordomus","version":"1.5.0","repository":"elsewhere","repository_id":"00000000000000000000000000000000","branch":"main","linked_worktree":false}"#.into()
}

/// I5040: the primary checkout's port is the policy's `server.port` when it declares one,
/// and derived from the checkout when it does not.
#[test]
fn a_declared_port_is_the_primary_checkouts_port() {
    let f = Fixture::new();
    let root = f.root();
    let derived = majordomus_cli::cli::checkout_port(&root);
    assert_eq!(
        derived,
        majordomus_cli::cli::primary_port(&majordomus_cli::repository::identity(&root))
    );
    let policy = std::fs::read_to_string(f.path(".ai/repo/policy.yaml")).unwrap();
    f.write(
        ".ai/repo/policy.yaml",
        &format!("{policy}server:\n  port: 8741\n"),
    );
    assert_eq!(majordomus_cli::cli::checkout_port(&root), 8741);
    let (code, out, err) = mj(
        &root,
        &["serve", "status", "--checkouts", "this", "--format", "json"],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["desired"]["port"], 8741, "{v}");
}

/// I5040 (2026-12-04): another repository's server on the port a checkout asks for is never
/// taken for this checkout's. `serve ensure` binds elsewhere and says ready only for its own
/// server; `serve status` names the other repository and the fix, for the derived port and
/// for a lease that names that port.
#[test]
fn another_repositorys_server_on_this_checkouts_port_is_named_and_never_ready() {
    let f = Fixture::new();
    let root = f.root();
    let port = answering_always(elsewhere());
    let policy = std::fs::read_to_string(f.path(".ai/repo/policy.yaml")).unwrap();
    f.write(
        ".ai/repo/policy.yaml",
        &format!("{policy}server:\n  port: {port}\n"),
    );

    // nothing serves this checkout: the port it derives is held by another repository
    let (code, out, err) = mj(
        &root,
        &["serve", "status", "--checkouts", "this", "--format", "json"],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let foreign = &v["foreign"];
    assert_eq!(foreign["port"], port, "{v}");
    assert_eq!(foreign["shadowed"], false, "{v}");
    assert_eq!(foreign["occupant"]["kind"], "majordomus", "{v}");
    assert_eq!(foreign["occupant"]["repository"], "elsewhere", "{v}");
    assert!(
        foreign["finding"]
            .as_str()
            .unwrap()
            .contains("repository `elsewhere`"),
        "{v}"
    );
    assert!(
        foreign["remedy"].as_str().unwrap().contains("server.port"),
        "{v}"
    );
    let (_, text, _) = mj(&root, &["serve", "status", "--checkouts", "this"]);
    assert!(
        text.contains("foreign    ") && text.contains("fix: "),
        "{text}"
    );

    // a lease naming that port names a server that is not this checkout's
    let lease = lease_path(&f);
    std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
    std::fs::write(
        &lease,
        format!(
            r#"{{"schema":"majordomus-mcp-lease/v1","pid":1,"token":"x","root":"{}","url":"http://127.0.0.1:{port}","started_at":"2026-12-04T00:00:00Z","version":"{}"}}"#,
            root.display(),
            majordomus_cli::VERSION
        ),
    )
    .unwrap();
    let (code, out, err) = mj(
        &root,
        &["serve", "status", "--checkouts", "this", "--format", "json"],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["standing"], "stale", "{v}");
    let reason = v["servers"][0]["reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("repository `elsewhere`") && reason.contains("answers there instead"),
        "{v}"
    );
    assert_eq!(v["foreign"]["shadowed"], true, "{v}");
    assert!(
        v["foreign"]["finding"]
            .as_str()
            .unwrap()
            .contains("shadowed"),
        "{v}"
    );

    // ensure replaces that lease with a server of this checkout, on another port
    let (code, a, err) = ensure(&root, &["--idle", "120"]);
    assert_eq!(code, 0, "{a}\n{err}");
    assert_eq!(a["standing"], "ready", "{a}");
    let url = a["url"].as_str().unwrap();
    assert!(
        !url.ends_with(&format!(":{port}")),
        "bound a port another repository answers on: {url}"
    );
    let (_, index) = get(url, "/").expect("this checkout's server answers");
    let index: Value = serde_json::from_str(&index).unwrap();
    assert_eq!(
        index["repository_id"],
        majordomus_cli::repository::identity(&root).as_str()
    );
    // and once its own server holds the lease, nothing foreign is reported
    let (_, out, _) = mj(
        &root,
        &["serve", "status", "--checkouts", "this", "--format", "json"],
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v.get("foreign").is_none(), "{v}");
    let (code, _, _) = mj(&root, &["serve", "stop"]);
    assert_eq!(code, 0);
}

/// I5040: `serve --port P` without `--fallback` refuses a port something already answers on
/// through loopback, naming it, rather than binding beside it.
#[test]
fn serve_refuses_a_port_loopback_already_answers_on() {
    let f = Fixture::new();
    let port = answering_always(elsewhere());
    let (code, out, err) = mj(
        &f.root(),
        &["serve", "--port", &port.to_string(), "--host", "0.0.0.0"],
    );
    assert_ne!(code, 0, "{out}\n{err}");
    assert!(
        err.contains(&format!("cannot bind 0.0.0.0:{port}"))
            && err.contains("repository `elsewhere`"),
        "{err}"
    );
    assert!(
        !lease_path(&f).exists(),
        "the lease of a server that never bound is released"
    );
}
