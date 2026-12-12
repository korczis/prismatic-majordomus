//! A fix proves its regression case fails without it (I3309).
//!
//! A profile that declares `verification.regression_proof` (the shipped `debugging` profile
//! does) finishes `completed` only when the case the task names is run twice and answers both
//! ways: at the commit the task started at, in a disposable worktree with only the case file
//! applied, it must fail; at the head, over the working tree as it stands, it must pass. A
//! case that passes on the base does not detect the defect the task fixed, whatever else it
//! tests, so it proves nothing about the fix and is refused by name.
//!
//! Before this, the requirement was a path predicate: any touched file under `test/` read as
//! the regression test, so an unrelated test edit satisfied a debugging task, and a case that
//! passed on the old code read exactly like one that caught the bug.
//!
//! The command a case runs under is the profile's (`verification.regression_command`, `{case}`
//! replaced by the case's quoted path and `{name}` by its quoted file stem), never the
//! caller's: what runs is what the repository declares in a tracked file.
//!
//! The judgement is [`RegressionVerdict`]; `prove` runs it and `gates.regression` serves it
//! to `majordomus finish`.

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The command a case runs under when the profile names none: the case is a script whose
/// exit status is its verdict.
pub(crate) const DEFAULT_COMMAND: &str = "sh {case}";

/// How many trailing lines of a run's output a proof keeps.
const TAIL_LINES: usize = 20;

/// The environment variables through which git is told which repository it is in. A case run
/// in the disposable worktree that inherited one of them would act on the head's checkout.
const GIT_LOCATION_VARS: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
];

/// What two runs of a regression case say about a fix.
///
/// Only [`RegressionVerdict::Proved`] lets a task finish `completed`; every other word names
/// why the case is not evidence of the fix.
///
/// ```
/// use majordomus_cli::gates::RegressionVerdict;
///
/// assert!(RegressionVerdict::Proved.proves());
/// // a case the old code already passes does not detect the defect
/// assert!(!RegressionVerdict::PassesOnBase.proves());
/// assert!(!RegressionVerdict::FailsOnHead.proves());
/// assert!(!RegressionVerdict::Unrunnable.proves());
/// assert_eq!(
///     serde_json::to_value(RegressionVerdict::PassesOnBase).unwrap(),
///     "passes_on_base"
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegressionVerdict {
    /// It fails at the base and passes at the head: the fix is what makes it pass.
    Proved,
    /// It passes at the base as well, so it does not detect the defect.
    PassesOnBase,
    /// It fails at the base and at the head: the fix does not make it pass.
    FailsOnHead,
    /// It could not be run on both sides, and the finding says why. Never a pass.
    Unrunnable,
}

impl RegressionVerdict {
    /// Does this verdict prove the fix? True only for [`RegressionVerdict::Proved`].
    ///
    /// ```
    /// use majordomus_cli::gates::RegressionVerdict;
    /// assert!(RegressionVerdict::Proved.proves());
    /// assert!(!RegressionVerdict::Unrunnable.proves(), "unknown is never a pass");
    /// ```
    pub fn proves(self) -> bool {
        matches!(self, RegressionVerdict::Proved)
    }
}

/// The record of a regression proof: the case, the command it ran under, both revisions,
/// both exits and the verdict they fold to.
///
/// ```
/// use majordomus_cli::gates::{RegressionProof, RegressionVerdict};
///
/// let proof: RegressionProof = serde_json::from_value(serde_json::json!({
///     "case": "test/cases/42_parser.sh",
///     "command": "sh 'test/cases/42_parser.sh'",
///     "base": "1111111111111111111111111111111111111111",
///     "head": "2222222222222222222222222222222222222222",
///     "base_exit": 1,
///     "head_exit": 0,
///     "verdict": "proved",
///     "finding": "fails at the base and passes at the head"
/// }))
/// .unwrap();
/// assert!(proof.verdict.proves());
/// assert_eq!(proof.base_exit, Some(1));
/// assert!(proof.base_tail.is_empty(), "no output kept is no output written");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RegressionProof {
    /// The case, repository-relative, as the task named it.
    pub case: String,
    /// The command both runs used, with the case substituted.
    pub command: String,
    /// The commit the case must fail at: the task's starting commit, resolved. As given when
    /// it does not resolve.
    pub base: String,
    /// The commit checked out at the head when the case ran there; the run covers the working
    /// tree, uncommitted changes included. Empty when git could not say.
    pub head: String,
    /// The case's exit at the base; -1 when a signal ended it. Absent when it did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_exit: Option<i32>,
    /// The case's exit at the head; -1 when a signal ended it. Absent when it did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_exit: Option<i32>,
    /// What the two runs say about the fix.
    pub verdict: RegressionVerdict,
    /// One sentence naming the case, the revisions and why the verdict is what it is.
    pub finding: String,
    /// The last lines the base run printed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_tail: String,
    /// The last lines the head run printed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub head_tail: String,
}

/// Refuse a case path that is not a plain repository-relative path: empty, absolute, or one
/// that climbs out of the repository.
pub(crate) fn validate_case(case: &str) -> Result<(), String> {
    if case.trim().is_empty() {
        return Err("the regression case is empty; name the case file".into());
    }
    let bad = Path::new(case)
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
    if bad {
        return Err(format!(
            "the regression case '{case}' is not a repository-relative path inside the repository"
        ));
    }
    Ok(())
}

/// `s` quoted for `sh`, so a path with a space or a quote stays one word.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command a case runs under: `template` with `{case}` replaced by the case's quoted path
/// and `{name}` by its quoted file stem.
pub(crate) fn command_for(template: &str, case: &str) -> String {
    let stem = Path::new(case)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    template
        .replace("{case}", &quote(case))
        .replace("{name}", &quote(&stem))
}

/// The full commit id `rev` names at `root`, or `None`.
fn resolve(root: &Path, rev: &str) -> Option<String> {
    // One chain rather than a `?` on the spawn: git that cannot be started and git that
    // answers no are the same `None`, and no test can keep git from starting.
    crate::git::read_only(root)
        .args([
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|id| !id.is_empty())
}

/// A git command at `root` that may write its metadata (a worktree is added and removed).
/// The repository's hooks are not run: a post-checkout hook of the head's checkout has no
/// business in a worktree that exists for one run of one case.
fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    for var in GIT_LOCATION_VARS {
        cmd.env_remove(var);
    }
    cmd.arg("-C").arg(root);
    cmd.args(["-c", "core.hooksPath=/dev/null"]);
    cmd.stdin(Stdio::null());
    cmd
}

/// The last [`TAIL_LINES`] lines of what a run printed, stdout before stderr.
fn tail(stdout: &[u8], stderr: &[u8]) -> String {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    );
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(TAIL_LINES);
    lines[from..].join("\n")
}

/// Run `command` with `sh -c` in `dir`: its exit (-1 for a signal) and the tail of its output.
fn run(dir: &Path, command: &str) -> Result<(i32, String), String> {
    let mut cmd = Command::new("sh");
    for var in GIT_LOCATION_VARS {
        cmd.env_remove(var);
    }
    let out = cmd
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("sh could not be started in {}: {e}", dir.display()))?;
    Ok((
        out.status.code().unwrap_or(-1),
        tail(&out.stdout, &out.stderr),
    ))
}

/// A path for the disposable worktree that nothing else holds.
fn scratch_path() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!("mj-regression-{}-{nanos}", std::process::id()))
}

/// Run the case at `base` in a disposable worktree holding only the case file from `root`.
/// The worktree is removed whatever the run did.
fn run_at_base(
    root: &Path,
    base: &str,
    case: &str,
    command: &str,
) -> Result<(i32, String), String> {
    let wt = scratch_path();
    let added = git(root)
        .args(["worktree", "add", "--detach", "--quiet"])
        .arg(&wt)
        .arg(base)
        .output();
    // One branch for git that cannot be started and git that refuses, the reason kept
    // either way: no test can keep git from starting, and both mean no worktree.
    if !added.as_ref().is_ok_and(|o| o.status.success()) {
        let reason = added.as_ref().map_or_else(ToString::to_string, |o| {
            String::from_utf8_lossy(&o.stderr).trim().to_string()
        });
        return Err(format!(
            "a worktree at the base could not be made: {reason}"
        ));
    }
    let dest = wt.join(case);
    let copied = dest
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(root.join(case), &dest).map(|_| ()))
        .map_err(|e| format!("the case could not be copied into the base worktree: {e}"));
    let result = copied.and_then(|()| run(&wt, command));
    let removed = git(root)
        .args(["worktree", "remove", "--force"])
        .arg(&wt)
        .output();
    if !removed.is_ok_and(|o| o.status.success()) {
        let _ = std::fs::remove_dir_all(&wt);
        let _ = git(root).args(["worktree", "prune"]).output();
    }
    result
}

/// Prove the case `case` of the repository at `root` against the commit `base`: run it under
/// `template` at the base, with only the case file applied, and at the head. Never refuses:
/// what could not be run is [`RegressionVerdict::Unrunnable`] with the reason.
pub(crate) fn prove(root: &Path, case: &str, base: &str, template: &str) -> RegressionProof {
    let command = command_for(template, case);
    let resolved = resolve(root, base);
    let mut proof = RegressionProof {
        case: case.to_string(),
        command: command.clone(),
        base: resolved.clone().unwrap_or_else(|| base.to_string()),
        head: resolve(root, "HEAD").unwrap_or_default(),
        base_exit: None,
        head_exit: None,
        verdict: RegressionVerdict::Unrunnable,
        finding: String::new(),
        base_tail: String::new(),
        head_tail: String::new(),
    };
    if !root.join(case).is_file() {
        proof.finding =
            format!("the regression case {case} is not a file in the working tree, so nothing ran");
        return proof;
    }
    let Some(base_id) = resolved else {
        proof.finding = format!(
            "the base '{base}' names no commit here, so {case} cannot be run without the fix"
        );
        return proof;
    };
    match run_at_base(root, &base_id, case, &command) {
        Ok((exit, out)) => {
            proof.base_exit = Some(exit);
            proof.base_tail = out;
        }
        Err(reason) => {
            proof.finding = format!("{case} could not be run at the base {base_id}: {reason}");
            return proof;
        }
    }
    match run(root, &command) {
        Ok((exit, out)) => {
            proof.head_exit = Some(exit);
            proof.head_tail = out;
        }
        Err(reason) => {
            proof.finding = format!("{case} could not be run at the head: {reason}");
            return proof;
        }
    }
    let short = |id: &str| id.chars().take(12).collect::<String>();
    let (b, h) = (short(&proof.base), short(&proof.head));
    let (verdict, finding) = match (proof.base_exit, proof.head_exit) {
        (Some(0), _) => (
            RegressionVerdict::PassesOnBase,
            format!(
                "{case} also passes on the base {b} (without the fix), so it is not a regression \
                 test of this fix: it must fail there and pass here"
            ),
        ),
        (_, Some(0)) => (
            RegressionVerdict::Proved,
            format!(
                "{case} fails on the base {b} (exit {}) and passes on the head {h}",
                proof.base_exit.unwrap_or(-1)
            ),
        ),
        _ => (
            RegressionVerdict::FailsOnHead,
            format!(
                "{case} fails on the base {b} and on the head {h} (exit {}): the fix does not \
                 make it pass",
                proof.head_exit.unwrap_or(-1)
            ),
        ),
    };
    proof.verdict = verdict;
    proof.finding = finding;
    proof
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A git repository with one commit holding `lib/value.txt` = `old`.
    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let g = |args: &[&str]| {
            let out = git(dir.path()).args(args).output().unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        g(&["init", "-q"]);
        g(&["config", "user.email", "t@example.com"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "commit.gpgsign", "false"]);
        std::fs::create_dir_all(dir.path().join("lib")).unwrap();
        std::fs::write(dir.path().join("lib/value.txt"), "old\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "base"]);
        dir
    }

    fn write_case(root: &Path, name: &str, body: &str) -> String {
        let rel = format!("test/{name}");
        std::fs::create_dir_all(root.join("test")).unwrap();
        std::fs::write(root.join(&rel), body).unwrap();
        rel
    }

    const CHECKS_NEW: &str = "grep -qx new lib/value.txt\n";

    #[test]
    fn a_case_that_fails_without_the_fix_and_passes_with_it_proves_it() {
        let repo = repository();
        let root = repo.path();
        let base = resolve(root, "HEAD").unwrap();
        std::fs::write(root.join("lib/value.txt"), "new\n").unwrap();
        let case = write_case(root, "value_is_new.sh", CHECKS_NEW);
        let p = prove(root, &case, "HEAD", DEFAULT_COMMAND);
        assert_eq!(p.verdict, RegressionVerdict::Proved, "{}", p.finding);
        assert_eq!(p.base, base);
        assert_eq!(
            p.head, base,
            "nothing committed yet: the head is the same commit"
        );
        assert_eq!((p.base_exit, p.head_exit), (Some(1), Some(0)));
        assert!(p.finding.contains("fails on the base"), "{}", p.finding);
        assert_eq!(p.command, "sh 'test/value_is_new.sh'");
        // the disposable worktree is gone
        let list = git(root).args(["worktree", "list"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&list.stdout).lines().count(), 1);
    }

    #[test]
    fn a_case_that_passes_on_the_base_is_refused_by_name() {
        let repo = repository();
        let root = repo.path();
        std::fs::write(root.join("lib/value.txt"), "new\n").unwrap();
        let case = write_case(root, "unrelated.sh", "echo unrelated; exit 0\n");
        let p = prove(root, &case, "HEAD", DEFAULT_COMMAND);
        assert_eq!(p.verdict, RegressionVerdict::PassesOnBase);
        assert!(p.finding.contains("test/unrelated.sh"), "{}", p.finding);
        assert!(p.finding.contains(&p.base[..12]), "{}", p.finding);
        assert_eq!(p.base_tail, "unrelated");
    }

    #[test]
    fn a_case_that_still_fails_on_the_head_is_refused() {
        let repo = repository();
        let root = repo.path();
        let case = write_case(root, "value_is_new.sh", CHECKS_NEW);
        let p = prove(root, &case, "HEAD", DEFAULT_COMMAND);
        assert_eq!(p.verdict, RegressionVerdict::FailsOnHead);
        assert_eq!(p.head_exit, Some(1));
        assert!(p.finding.contains("does not make it pass"), "{}", p.finding);
    }

    #[test]
    fn what_cannot_be_run_is_unrunnable_and_says_why() {
        let repo = repository();
        let root = repo.path();
        let missing = prove(root, "test/none.sh", "HEAD", DEFAULT_COMMAND);
        assert_eq!(missing.verdict, RegressionVerdict::Unrunnable);
        assert!(
            missing.finding.contains("not a file"),
            "{}",
            missing.finding
        );

        let case = write_case(root, "value_is_new.sh", CHECKS_NEW);
        let nobase = prove(root, &case, "no-such-rev", DEFAULT_COMMAND);
        assert_eq!(nobase.verdict, RegressionVerdict::Unrunnable);
        assert_eq!(nobase.base, "no-such-rev");
        assert!(
            nobase.finding.contains("names no commit"),
            "{}",
            nobase.finding
        );

        // a worktree that cannot be made at the base, and a case that cannot be copied into
        // one: both say so, and neither leaves a worktree behind
        let zeros = "0000000000000000000000000000000000000000";
        let refused = run_at_base(root, zeros, &case, "true").unwrap_err();
        assert!(refused.contains("could not be made"), "{refused}");
        let base = resolve(root, "HEAD").unwrap();
        let uncopied = run_at_base(root, &base, "test/missing.sh", "true").unwrap_err();
        assert!(uncopied.contains("could not be copied"), "{uncopied}");
        let list = git(root).args(["worktree", "list"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&list.stdout).lines().count(), 1);
    }

    /// Only `proved` proves the fix; every other verdict, unknown included, does not.
    #[test]
    fn only_a_proved_verdict_proves_the_fix() {
        assert!(RegressionVerdict::Proved.proves());
        for v in [
            RegressionVerdict::PassesOnBase,
            RegressionVerdict::FailsOnHead,
            RegressionVerdict::Unrunnable,
        ] {
            assert!(!v.proves(), "{v:?}");
        }
    }

    /// A case the base's checkout has no directory for (a file stands where its parent
    /// would be) cannot be run there: the proof is unrunnable, names the base, and leaves
    /// no worktree behind.
    #[test]
    fn a_case_the_base_has_no_place_for_is_unrunnable_at_the_base() {
        let repo = repository();
        let root = repo.path();
        let g = |args: &[&str]| {
            let out = git(root).args(args).output().unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        std::fs::write(
            root.join("test"),
            "a file where the case's directory goes\n",
        )
        .unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "test is a file"]);
        let base = resolve(root, "HEAD").unwrap();
        std::fs::remove_file(root.join("test")).unwrap();
        let case = write_case(root, "value_is_new.sh", CHECKS_NEW);
        let p = prove(root, &case, "HEAD", DEFAULT_COMMAND);
        assert_eq!(p.verdict, RegressionVerdict::Unrunnable);
        assert_eq!((p.base_exit, p.head_exit), (None, None));
        assert!(
            p.finding
                .contains(&format!("could not be run at the base {base}")),
            "{}",
            p.finding
        );
        assert!(p.finding.contains("could not be copied"), "{}", p.finding);
        let list = git(root).args(["worktree", "list"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&list.stdout).lines().count(), 1);
    }

    /// A checkout that is gone by the time the head's run starts cannot run the case there:
    /// the base's exit is kept, the head's is absent, and the proof is unrunnable.
    #[test]
    fn a_checkout_gone_before_the_head_run_is_unrunnable_at_the_head() {
        let repo = repository();
        let outer = tempfile::tempdir().unwrap();
        let link = outer.path().join("checkout");
        std::os::unix::fs::symlink(repo.path(), &link).unwrap();
        let case = write_case(repo.path(), "value_is_new.sh", CHECKS_NEW);
        // the run at the base removes the link the head's run would start in
        let template = format!("sh {{case}}; rm {}", quote(&link.to_string_lossy()));
        let p = prove(&link, &case, "HEAD", &template);
        assert!(!link.exists(), "the base's run removed the checkout's link");
        assert_eq!(p.verdict, RegressionVerdict::Unrunnable);
        assert_eq!((p.base_exit, p.head_exit), (Some(0), None));
        assert!(
            p.finding.contains("could not be run at the head"),
            "{}",
            p.finding
        );
    }

    /// A worktree git refuses to remove (its `.git` file is gone) is still removed: the
    /// directory is deleted and its record pruned, and the run's own result stands.
    #[test]
    fn a_worktree_git_cannot_remove_is_deleted_and_pruned() {
        let repo = repository();
        let root = repo.path();
        let base = resolve(root, "HEAD").unwrap();
        let case = write_case(root, "value_is_new.sh", CHECKS_NEW);
        let (exit, wt) = run_at_base(root, &base, &case, "rm .git && pwd; exit 3")
            .expect("the run itself went through");
        assert_eq!(exit, 3);
        assert!(wt.contains("mj-regression-"), "{wt}");
        assert!(
            !Path::new(&wt).exists(),
            "the worktree's directory is deleted: {wt}"
        );
        let list = git(root).args(["worktree", "list"]).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&list.stdout).lines().count(),
            1,
            "the refused worktree is pruned: {list:?}"
        );
    }

    #[test]
    fn a_case_is_a_plain_relative_path_and_its_command_quotes_it() {
        assert!(validate_case("test/cases/1_a.sh").is_ok());
        assert!(validate_case("./test/a.sh").is_ok());
        assert!(validate_case("").is_err());
        assert!(validate_case("/etc/passwd").is_err());
        assert!(validate_case("test/../../x").is_err());
        assert_eq!(
            command_for("bash test/run.sh {name}", "test/cases/16_profiles.sh"),
            "bash test/run.sh '16_profiles'"
        );
        assert_eq!(command_for("sh {case}", "it's.sh"), "sh 'it'\\''s.sh'");
        assert_eq!(command_for("sh {case}", ""), "sh ''");
    }

    #[test]
    fn a_run_that_cannot_start_says_where_and_a_signal_is_minus_one() {
        let nowhere = Path::new("/nonexistent/mj-regression-dir");
        let err = run(nowhere, "true").unwrap_err();
        assert!(err.contains("could not be started"), "{err}");
        let repo = repository();
        assert_eq!(run(repo.path(), "kill -9 $$").unwrap().0, -1);
    }

    #[test]
    fn the_tail_keeps_the_last_lines_stdout_first() {
        let many: String = (1..=30).map(|n| format!("{n}\n")).collect();
        let t = tail(many.as_bytes(), b"err\n");
        assert_eq!(t.lines().count(), TAIL_LINES);
        assert_eq!(t.lines().last(), Some("err"));
        assert_eq!(tail(b"", b""), "");
    }
}
