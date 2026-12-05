//! A hosted hub's node seed leaves its process environment once read, and no child process
//! the server spawns inherits it (I4935).
//!
//! The server is started as the hosted hub's start command starts it, with
//! `--node-seed-env`, and with a stand-in `git` first on `PATH` that writes the environment
//! of every invocation to a file before running the real git: the server's discovery and
//! its board spawn git, so what those children were given is on disk to be read. A control
//! run proves the stand-in records a seed its parent holds, so an empty finding is not a
//! stand-in that records nothing.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{dist_share, Fixture, Served};
use serde_json::Value;

/// The variable a hosted hub's start command names (`deploy::render`).
const VAR: &str = "MAJORDOMUS_MESH_NODE_SEED";

/// An obviously fake seed: 32 bytes of hex, never a real node's key.
fn fake_seed() -> String {
    "5e".repeat(32)
}

/// A directory holding a stand-in `git` that writes its environment to `<log>/<pid>.env` and
/// then runs the real git with its arguments.
fn recording_git(dir: &Path, log: &Path) -> PathBuf {
    let real = which("git");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(log).unwrap();
    let script = bin.join("git");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nenv > '{}/'$$.env\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// The first `name` on this process's `PATH`.
fn which(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} on PATH"))
}

/// Every environment the stand-in recorded, one string per invocation.
fn recorded(log: &Path) -> Vec<String> {
    std::fs::read_dir(log)
        .unwrap()
        .filter_map(|e| std::fs::read_to_string(e.unwrap().path()).ok())
        .collect()
}

/// `PATH` with `first` in front of it.
fn path_with(first: &Path) -> String {
    let mut dirs = vec![first.to_path_buf()];
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    std::env::join_paths(dirs)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// The environment block process `pid` was started with, as another process reads it: empty
/// when the system refuses to show it, which a hub that forbids inspection may.
fn environment_block(pid: u32) -> String {
    if cfg!(target_os = "linux") {
        std::fs::read(format!("/proc/{pid}/environ"))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    } else {
        let out = Command::new("ps")
            .args(["eww", "-p", &pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

/// A hub started with its seed in the environment activates the mesh as that seed's node,
/// and none of the git processes it spawns is given the variable or the seed's value.
#[test]
fn seed_not_inherited() {
    let seed = fake_seed();
    let key = majordomus_cli::mesh::NodeIdentity::from_seed_hex(&seed, "test")
        .unwrap()
        .public
        .public_key;
    let f = Fixture::new();
    f.write(
        ".ai/repo/mesh/majordomus.yaml",
        &format!(
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n\
             multicast:\n  enabled: false\ntailscale:\n  enabled: false\n\
             trust:\n  policy: deny_unknown\n  allow:\n    - {key}\n"
        ),
    );
    // committed: the trunk's copy of the declaration is the one obeyed
    f.commit("the mesh");

    let work = tempfile::tempdir().unwrap();
    let control = work.path().join("control");
    let bin = recording_git(work.path(), &control);

    // control: the stand-in records a seed its parent holds
    let out = Command::new(bin.join("git"))
        .arg("--version")
        .env(VAR, &seed)
        .output()
        .unwrap();
    assert!(out.status.success(), "the stand-in runs the real git");
    let seen = recorded(&control);
    assert_eq!(seen.len(), 1, "one invocation, one record");
    assert!(
        seen[0].contains(&format!("{VAR}={seed}")),
        "the stand-in records what its parent passed"
    );

    // the hub: its children are recorded in a log of their own
    let log = work.path().join("children");
    let bin = recording_git(&work.path().join("served"), &log);
    let state = work.path().join("state");
    let path = path_with(&bin);
    let s = Served::start_with_env(
        &f.root(),
        &["--node-seed-env", VAR],
        &[
            (VAR, seed.as_str()),
            ("PATH", path.as_str()),
            ("XDG_STATE_HOME", state.to_str().unwrap()),
        ],
    );

    // the mesh is active as the seed's node: the seed was read before it left
    let deadline = Instant::now() + Duration::from_secs(60);
    let mesh: Value = loop {
        let (status, mesh) = s.get("/api/v1/mesh");
        assert_eq!(status, 200);
        if mesh["active"] == Value::Bool(true) || Instant::now() > deadline {
            break mesh;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(mesh["active"], Value::Bool(true), "{mesh}");
    assert_eq!(mesh["identity"]["public_key"].as_str(), Some(key.as_str()));
    // the board spawns git as well: ask for it, so that a child of a request is recorded too
    let _ = s.request("GET", "/api/v1/peers", None);
    // nor does the environment block the hub was started with still show it: what
    // `/proc/<pid>/environ` and `ps eww` read, and what any process of the user, a child of
    // the hub among them, could read until the seed was overwritten where it lay. The entry
    // is `{VAR}=`: `ps eww` prints the command line first, and it names the variable in its
    // `--node-seed-env` argument, which is no environment entry
    let started_with = environment_block(s.child.id());
    assert!(
        !started_with.contains(&format!("{VAR}=")),
        "the hub's own environment block holds an entry {VAR}="
    );
    assert!(
        !started_with.contains(&seed),
        "the hub's own environment block holds the seed"
    );
    drop(s);

    let children = recorded(&log);
    assert!(!children.is_empty(), "the server spawned git at least once");
    for env in &children {
        assert!(
            !env.lines().any(|l| l.starts_with(&format!("{VAR}="))),
            "a child of the hub inherited {VAR}"
        );
        assert!(!env.contains(&seed), "a child of the hub holds the seed");
    }
}

/// A handover that carries the seed's value is not published while the seed's variable is
/// set, because a seed is a secret by its name; the same value under an unmarked name is no
/// secret, and the same handover publishes.
#[test]
fn a_handover_carrying_the_seed_is_not_published() {
    let seed = fake_seed();
    let f = Fixture::new();
    f.git(&["checkout", "-qb", "feature/x"]);
    let dir = f.root().join(".ai/local/state/handovers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("20261203T120000Z--feature-x--0000000--00.md"),
        format!(
            "---\nschema_version: 1\ncreated_at: 2026-12-03T12:00:00Z\ntask_id: none\n\
             branch: feature/x\nworking_tree: clean\n---\n\n# Objective\nShip x\n\n\
             # Current State\nhalf\n\n# Next Action\nuse {seed}\n"
        ),
    )
    .unwrap();
    let home = f.parent().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let publish = |name: &str| {
        common::majordomus()
            .args(["continuity", "publish"])
            .current_dir(f.root())
            .env("HOME", &home)
            .env("XDG_STATE_HOME", home.join("state"))
            .env("MAJORDOMUS_LOG", "error")
            .env("MAJORDOMUS_SHARE", dist_share())
            .env(name, &seed)
            .stdin(Stdio::null())
            .output()
            .expect("spawn majordomus")
    };

    let refused = publish(VAR);
    let err = String::from_utf8_lossy(&refused.stderr);
    assert_ne!(refused.status.code(), Some(0), "{err}");
    assert!(err.contains("the handover is not published"), "{err}");
    assert!(err.contains(VAR), "the refusal names the variable: {err}");
    assert!(!err.contains(&seed), "the refusal does not repeat the seed");

    let published = publish("MAJORDOMUS_TEST_PLAIN_VALUE");
    assert_eq!(
        published.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
}
