//! A hosted hub's node seed through the built executable (I4935): `serve --node-seed-env`
//! takes the seed out of its environment before it starts anything, so that no child it
//! spawns inherits it while the mesh still runs as the node the seed names, and the
//! continuity classifier treats the seed variable as a secret.
//!
//! The children are observed, not assumed: the `git` the server finds on its `PATH` is a
//! stand-in that writes its own environment to a file and then runs the real git.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{dist_share, Fixture, Served};
use serde_json::{json, Value};

/// The variable a deployment's generated start command names (ADR 0220).
const SEED_VAR: &str = "MAJORDOMUS_MESH_NODE_SEED";

/// The real git, found on this process's `PATH`.
fn real_git() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("git"))
        .find(|p| p.is_file())
        .expect("git on PATH")
}

/// A directory holding a `git` that writes its environment to a file of its own under
/// `probe` and then runs the real git with the same arguments.
fn git_probe(dir: &Path, probe: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(probe).unwrap();
    let script = bin.join("git");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nenv > \"{}/$$.env\"\nexec \"{}\" \"$@\"\n",
            probe.display(),
            real_git().display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// Every environment the probe recorded, one per child.
fn recorded(probe: &Path) -> Vec<String> {
    std::fs::read_dir(probe)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect()
}

/// Run `cmd`, waiting while the program it starts is still open for writing in a process
/// another test thread forked (ETXTBSY on Linux): what a freshly written script can meet.
fn output(cmd: &mut Command) -> std::process::Output {
    for _ in 0..50 {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other.expect("run"),
        }
    }
    cmd.output().expect("run")
}

#[test]
fn seed_not_inherited() {
    let f = Fixture::new();
    let seed = "4935".repeat(16);
    let key = majordomus_cli::mesh::NodeIdentity::from_seed_hex(&seed, "test")
        .unwrap()
        .public
        .public_key;
    // the hub's own key is trusted, every socket-opening transport is off
    f.write(
        ".ai/repo/mesh/majordomus.yaml",
        &format!(
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n\
             multicast:\n  enabled: false\ntailscale:\n  enabled: false\n\
             cooperation:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n    - {key}\n"
        ),
    );
    // committed: a working tree never widens trust past its trunk's copy
    f.commit("the mesh declaration");
    let probe = f.parent().join("probe");
    let bin = git_probe(&f.parent(), &probe);
    let path = std::env::join_paths(
        std::iter::once(bin.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();

    // the probe sees a seed its parent holds: the control that makes its silence mean something
    let control = output(
        Command::new(bin.join("git"))
            .arg("--version")
            .env(SEED_VAR, &seed),
    );
    assert!(control.status.success(), "{control:?}");
    let seen = recorded(&probe);
    assert_eq!(seen.len(), 1);
    assert!(seen[0].contains(&format!("{SEED_VAR}={seed}")));
    std::fs::remove_dir_all(&probe).unwrap();
    std::fs::create_dir_all(&probe).unwrap();

    let home = f.parent().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let state = home.join("state");
    let mut s = Served::start_with_env(
        &f.root(),
        &["--node-seed-env", SEED_VAR],
        &[
            (SEED_VAR, seed.as_str()),
            ("PATH", path.to_str().unwrap()),
            ("HOME", home.to_str().unwrap()),
            ("XDG_STATE_HOME", state.to_str().unwrap()),
        ],
    );
    // the hub runs as the node its seed names, the seed read once and held
    let (status, mesh) = s.get("/api/v1/mesh");
    assert_eq!(status, 200, "{mesh}");
    assert_eq!(mesh["active"], json!(true), "{mesh}");
    assert_eq!(mesh["identity"]["public_key"], json!(key), "{mesh}");
    // and a request that reads the repository starts git again, after the mesh is up
    let (status, _) = s.get("/api/v1/objects?kind=rule");
    assert_eq!(status, 200);
    assert_eq!(s.stop(), 0, "serve ends cleanly");

    let children = recorded(&probe);
    assert!(
        !children.is_empty(),
        "the server started no git: the probe proves nothing"
    );
    for env in &children {
        assert!(
            !env.lines().any(|l| l.starts_with(&format!("{SEED_VAR}="))),
            "a child inherited the seed variable"
        );
        assert!(!env.contains(&seed), "a child saw the seed's value");
    }
}

/// `continuity publish` refuses a handover carrying the value of the seed variable, as it
/// refuses a token's: the classifier names the seed a secret. The same value under a name
/// that marks nothing is published, so the refusal is the name's.
#[test]
fn the_seed_variable_is_classified_as_a_secret() {
    let f = Fixture::new();
    f.git(&["checkout", "-qb", "feature/x"]);
    let home = f.parent().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let value = "an-ordinary-looking-value";
    let dir = f.root().join(".ai/local/state/handovers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("20261203T120000Z--feature-x--0000000--00.md"),
        format!(
            "---\nschema_version: 1\ncreated_at: 2026-12-03T12:00:00Z\ntask_id: none\n\
             branch: feature/x\nworking_tree: clean\n---\n\n# Objective\nShip x\n\n\
             # Current State\nhalf\n\n# Next Action\nuse {value}\n"
        ),
    )
    .unwrap();
    let publish = |var: &str| {
        let out = common::majordomus()
            .args(["continuity", "publish", "--format", "json"])
            .current_dir(f.root())
            .env("HOME", &home)
            .env("XDG_STATE_HOME", home.join("state"))
            .env(var, value)
            .env("MAJORDOMUS_LOG", "error")
            .env("MAJORDOMUS_SHARE", dist_share())
            .output()
            .expect("spawn majordomus");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (code, out, err) = publish(SEED_VAR);
    assert_ne!(code, Some(0), "{out}{err}");
    assert!(
        err.contains("the value of a secret environment variable"),
        "{err}"
    );
    assert!(
        !err.contains(value),
        "the refusal repeats the secret: {err}"
    );

    let (code, out, err) = publish("MAJORDOMUS_MESH_NODE_COLOUR");
    assert_eq!(code, Some(0), "{out}{err}");
    let published: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(published["written"], true, "{published}");
}
