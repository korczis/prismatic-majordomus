//! The follower of an enrolled node, end to end in one process tree (ADR 0235; I2721, I4728):
//! this crate's own executable laid out as an installation `install.sh` would lay it out, a
//! repository whose committed mesh declaration admits the node's key, a release base served
//! over a real local HTTP connection, and the installed tool's own server running the
//! follower. test/cases/2721 proves the same against the real installer and a real release;
//! this proves it where the coverage of the executable is measured.

mod common;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{without_session_environment, Fixture, BIN};

/// A release base: each path its body, anything else 404, one connection at a time.
fn serve(files: Vec<(&'static str, String)>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body) = match files.iter().find(|(p, _)| *p == path) {
                Some((_, b)) => ("200 OK", b.clone()),
                None => ("404 Not Found", "missing".to_string()),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

/// A stand-in install.sh: with provenance required it refuses unless the stand-in GitHub CLI
/// is signed in (a file the test writes), and otherwise writes a launcher that reports the
/// version it was asked for and answers `serve ensure` as a new server would.
fn installer(signed_in: &Path) -> String {
    format!(
        "set -e\nv=$2; dir=$6\n\
         if [ \"${{MAJORDOMUS_REQUIRE_PROVENANCE:-0}}\" = 1 ] && [ ! -e '{}' ]; then\n\
           echo \"the archive's provenance could not be verified\" >&2; exit 1; fi\n\
         mkdir -p \"$dir\"\n\
         printf '#!/bin/sh\\ncase \"$1\" in version) echo \"majordomus %s\";; *) echo ready;; esac\\n' \
           \"${{v#v}}\" > \"$dir/majordomus\"\n\
         chmod 755 \"$dir/majordomus\"\n\
         printf 'Verified:\\n  provenance (built by github.com/x/y) and checksum\\n'\n",
        signed_in.display()
    )
}

/// This crate's executable, installed as `version` under `root`: `<prefix>/versions/<version>/`
/// holding the executable in `libexec/` and the distribution in `share/`, and a launcher that
/// says where it is, as install.sh's does.
fn install(root: &Path, version: &str) -> (PathBuf, PathBuf) {
    let prefix = root.join("prefix");
    let tree = prefix.join("versions").join(version);
    std::fs::create_dir_all(tree.join("libexec")).unwrap();
    let copied = Command::new("cp")
        .arg("-R")
        .arg(common::dist_share())
        .arg(tree.join("share"))
        .status()
        .unwrap();
    assert!(copied.success());
    std::fs::write(
        tree.join("share/version.txt"),
        format!("version={version}\n"),
    )
    .unwrap();
    let exe = tree.join("libexec/majordomus-cli");
    std::fs::copy(BIN, &exe).unwrap();
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let launcher = bin.join("majordomus");
    std::fs::write(
        &launcher,
        format!(
            "#!/bin/sh\nMAJORDOMUS_LAUNCHER=\"$0\"; export MAJORDOMUS_LAUNCHER\n\
             MAJORDOMUS_SHARE='{}'; export MAJORDOMUS_SHARE\nexec '{}' \"$@\"\n",
            tree.join("share").display(),
            exe.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(
        &launcher,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    (prefix, launcher)
}

fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    panic!("never: {what}");
}

#[test]
fn an_enrolled_installed_node_refuses_unverified_provenance_then_installs_and_hands_over() {
    let dir = tempfile::tempdir().unwrap();
    let (prefix, launcher) = install(dir.path(), "0.0.9");
    let signed_in = dir.path().join("gh-signed-in");
    let base = serve(vec![
        (
            "/releases/latest.json",
            r#"{"version":"1.0.0","tag":"v1.0.0"}"#.to_string(),
        ),
        ("/install.sh", installer(&signed_in)),
    ]);

    // a repository whose committed declaration admits this node's key
    let seed = "21".repeat(32);
    let key = majordomus_cli::mesh::NodeIdentity::from_seed_hex(&seed, "test")
        .unwrap()
        .public
        .public_key;
    let repo = Fixture::new();
    repo.write(
        ".ai/repo/mesh/majordomus.yaml",
        &format!(
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n\
             multicast:\n  enabled: false\ntailscale:\n  enabled: false\n\
             trust:\n  policy: deny_unknown\n  allow:\n    - {key}\n"
        ),
    );
    repo.commit("the mesh");

    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let log = dir.path().join("server.log");
    let mut command = Command::new(&launcher);
    without_session_environment(&mut command);
    let mut server = command
        .args([
            "serve",
            "--port",
            "0",
            "--idle",
            "3600",
            "--discovery",
            "filesystem",
            "--node-seed-env",
            "FOLLOWER_TEST_SEED",
        ])
        .current_dir(repo.root())
        .env("HOME", &home)
        .env("XDG_STATE_HOME", dir.path().join("state"))
        .env("FOLLOWER_TEST_SEED", &seed)
        .env("MAJORDOMUS_NO_BUILD", "1")
        .env("MAJORDOMUS_RELEASE_BASE_URL", &base)
        .env("MAJORDOMUS_INSECURE_BASE_URL", "1")
        .env("MAJORDOMUS_SELF_UPDATE_INTERVAL", "1")
        // an environment that would weaken provenance does not weaken the follower (I4728)
        .env("MAJORDOMUS_REQUIRE_PROVENANCE", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .expect("the installed server starts");

    let record = prefix.join("self-update.json");
    let read = || -> serde_json::Value {
        std::fs::read_to_string(&record)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    };
    // signed out: refused on provenance, recorded as such, and the version kept
    wait_for(
        "the follower refuses unverified provenance",
        Duration::from_secs(90),
        || read()["provenance_refused"]["version"] == "1.0.0",
    );
    let refused = read();
    assert!(refused["failed"].as_array().is_none_or(|f| f.is_empty()));
    assert!(
        refused["installed"].is_null(),
        "nothing installed: {refused}"
    );
    assert!(refused["reason"]
        .as_str()
        .unwrap_or_default()
        .contains("checksum alone"));

    // signed in, and the refusal's hold over (twelve one-second intervals): installed, read
    // back, and the server handed over to the new launcher
    std::fs::write(&signed_in, "").unwrap();
    wait_for(
        "the follower installs the verified release",
        Duration::from_secs(120),
        || read()["installed"] == "1.0.0",
    );
    let state = read();
    assert!(state["handover"]
        .as_str()
        .unwrap_or_default()
        .contains("serve ensure: ready"));
    assert!(!prefix.join("self-update.lock").exists());

    // the follower ends before the server does: with its version file gone this executable is
    // no installation, so the next round returns nothing and the thread leaves its loop. The
    // coverage profile the server writes as it exits is then never written while that thread
    // is inside the loop, which made a measurement of it untrustworthy (28c, run 46637359686)
    std::fs::remove_file(prefix.join("versions/0.0.9/share/version.txt")).unwrap();
    wait_for("the follower ends", Duration::from_secs(60), || {
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .contains("self-update follower ends")
    });

    // closing stdin stops the server by its own return, so it writes its profile
    drop(server.stdin.take());
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until && server.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = server.kill();
    let _ = server.wait();
}
