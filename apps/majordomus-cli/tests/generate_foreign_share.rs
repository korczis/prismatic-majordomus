//! `majordomus generate` refuses a share that `MAJORDOMUS_SHARE` carried in from another
//! worktree of the same repository, and writes nothing (I4965).

mod common;

use common::{dist_share, majordomus, Fixture};

#[test]
fn generate_refuses_the_share_of_a_sibling_worktree_and_writes_nothing() {
    let f = Fixture::new();
    let root = f.root();
    // The primary checkout carries a share of its own, as every worktree of this
    // repository does.
    let copied = std::process::Command::new("cp")
        .arg("-R")
        .arg(dist_share())
        .arg(root.join("share"))
        .status()
        .expect("cp runs");
    assert!(copied.success());
    let linked = root.with_file_name("repo-wt");
    f.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "feature/x",
        linked.to_str().unwrap(),
    ]);
    let linked = linked.canonicalize().unwrap();

    let out = majordomus()
        .args(["generate", "--check"])
        .current_dir(&linked)
        .env("MAJORDOMUS_SHARE", root.join("share"))
        .output()
        .expect("spawn majordomus");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(15), "{err}");
    assert!(err.contains("another worktree"), "{err}");
    assert!(
        err.contains(&format!("own share is {}", linked.join("share").display())),
        "{err}"
    );
    assert!(
        !linked.join("docs/generated").exists(),
        "a refused generate wrote nothing"
    );
}
