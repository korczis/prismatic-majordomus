//! A staged merge dates a decision by the merge's history, not HEAD's alone (I5056).
//!
//! While `git merge --no-commit` is in progress, a decision the other side added is in the
//! tree, but the commit that added it is reachable only from MERGE_HEAD. The changelog must
//! still list it under the release that carried it, exactly as it does once the merge is
//! committed, and two compositions over the same staged merge must agree.

use std::path::Path;
use std::process::Command;

use majordomus_cli::model::{Object, Provenance};
use majordomus_cli::release::changelog::{compose_published, ADR_KIND, RELEASE_KIND};

const ADR_PATH: &str = ".ai/repo/adrs/0001-staged-merges-converge.md";
const RELEASE_PATH: &str = ".ai/repo/releases/v0.1.0.yaml";

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("the directory");
    std::fs::write(path, text).expect("the file");
}

fn commit(root: &Path, message: &str) -> String {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

fn object(kind: &str, identity: &str, path: &str, metadata: serde_json::Value) -> Object {
    let directory = Path::new(path)
        .parent()
        .expect("a directory")
        .to_string_lossy()
        .into_owned();
    Object {
        kind: kind.into(),
        identity: identity.into(),
        uri: format!("majordomus://{kind}/{identity}"),
        title: Some(identity.into()),
        description: None,
        metadata,
        body: String::new(),
        content: String::new(),
        media_type: "text/markdown",
        provenance: Provenance {
            path: path.into(),
            directory,
            source_class: kind.into(),
            section: None,
            bytes: 0,
            member: None,
        },
    }
}

/// The layer's view of the merged tree: the decision and the release record that carried it.
fn objects(release: &str) -> Vec<Object> {
    vec![
        object(
            ADR_KIND,
            "ADR-0001",
            ADR_PATH,
            serde_json::json!({
                "id": "ADR-0001",
                "title": "Staged merges converge",
                "status": "accepted",
                "date": "2026-12-05",
            }),
        ),
        object(
            RELEASE_KIND,
            "v0.1.0",
            RELEASE_PATH,
            serde_json::json!({
                "schema": "release/v1",
                "version": "0.1.0",
                "tag": "v0.1.0",
                "channel": "stable",
                "commit": release,
                "published_at": "2026-12-05T00:00:00Z",
                "artifacts": [],
            }),
        ),
    ]
}

/// An older branch, and a side branch that adds a decision and then the record of the
/// release whose commit holds it, merged into the older one with `--no-commit`.
fn staged_merge() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path();
    git(root, &["init", "-q", "-b", "older"]);
    write(root, "README.md", "# Fixture\n");
    commit(root, "chore: start");

    git(root, &["checkout", "-q", "-b", "side"]);
    write(
        root,
        ADR_PATH,
        "---\nid: ADR-0001\ntitle: Staged merges converge\nstatus: accepted\n\
         date: 2026-12-05\n---\n\n# Staged merges converge\n",
    );
    let release = commit(root, "docs(adr): staged merges converge");
    write(
        root,
        RELEASE_PATH,
        &format!(
            "schema: release/v1\nversion: \"0.1.0\"\ntag: v0.1.0\nchannel: stable\n\
             commit: {release}\npublished_at: \"2026-12-05T00:00:00Z\"\nartifacts: []\n"
        ),
    );
    commit(root, "chore(release): record v0.1.0");

    git(root, &["checkout", "-q", "older"]);
    write(root, "NOTES.md", "work the older branch did meanwhile\n");
    commit(root, "docs: older work");
    git(root, &["merge", "--no-commit", "--no-ff", "-q", "side"]);
    git(root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]);
    (dir, release)
}

fn decisions_of(changelog: &majordomus_cli::release::model::Changelog) -> Vec<String> {
    changelog
        .sections
        .iter()
        .find(|s| s.version == "0.1.0")
        .expect("a section for the release")
        .decisions
        .iter()
        .map(|d| d.id.clone())
        .collect()
}

#[test]
fn a_staged_merge_lists_the_decision_under_the_release_that_carried_it() {
    let (dir, release) = staged_merge();
    let root = dir.path();
    let objects = objects(&release);

    let staged = compose_published(root, &objects);
    assert_eq!(
        decisions_of(&staged),
        vec!["ADR-0001".to_string()],
        "the decision MERGE_HEAD added is listed under the release that carried it"
    );

    let again = compose_published(root, &objects);
    assert_eq!(staged, again, "two compositions of one staged merge agree");

    git(root, &["commit", "-q", "--no-edit"]);
    let committed = compose_published(root, &objects);
    assert_eq!(
        staged, committed,
        "the staged merge composes as the merge commit that records it"
    );
}
