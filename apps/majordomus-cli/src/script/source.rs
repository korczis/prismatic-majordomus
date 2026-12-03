//! Where a script comes from: a file git tracks under `.ai/repo/scripts/`, and nothing else.
//!
//! A caller names a script; it never hands one over. The name is resolved to
//! `.ai/repo/scripts/<name>.rhai` under the repository root, and the resolution refuses,
//! naming why, everything that would make the program something other than a reviewed file:
//!
//! - an absolute path, and a `.` or `..` component — a name is relative to the scripts
//!   directory and stays inside it;
//! - another extension — `x.sh` is not `x.rhai`, and the name is not a glob;
//! - a character outside `A-Z a-z 0-9 _ -` in a component, so a name can never carry git
//!   pathspec magic into the tracked-file lookup;
//! - a link whose target leaves the scripts directory;
//! - a file git does not track: an untracked file is a program nobody reviewed.

use std::path::Path;

/// The directory every script lives in, relative to the repository root.
pub(crate) const SCRIPTS: &str = ".ai/repo/scripts";

/// The extension a script carries.
const EXTENSION: &str = ".rhai";

/// A script resolved to a tracked file: its repository-relative path, which every error
/// names, and the file to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    /// Repository-relative, with `/` separators: `.ai/repo/scripts/scoring.rhai`.
    pub(crate) relative: String,
    /// The script's text.
    pub(crate) text: String,
}

/// Resolve a script's name under `root`, or say why it is refused.
pub(crate) fn resolve(root: &Path, name: &str) -> Result<Source, String> {
    if name.starts_with('/') || name.starts_with('\\') || Path::new(name).is_absolute() {
        return Err("an absolute path; a script is named relative to the scripts directory".into());
    }
    let stem = name.strip_suffix(EXTENSION).unwrap_or(name);
    for component in stem.split('/') {
        if component == ".." || component == "." {
            return Err(format!(
                "the component {component:?} would leave {SCRIPTS}; a script is named inside it"
            ));
        }
        if component.contains('.') {
            return Err(format!("not a {EXTENSION} script: {name:?}"));
        }
        let valid = !component.is_empty()
            && component
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid {
            return Err(format!(
                "the component {component:?} is not a script name (A-Z a-z 0-9 _ -)"
            ));
        }
    }
    let relative = format!("{SCRIPTS}/{stem}{EXTENSION}");
    // the directory first: a repository without one names it, and the file's own error
    // below is then about the file
    let scripts = root
        .join(SCRIPTS)
        .canonicalize()
        .map_err(|e| format!("{SCRIPTS} cannot be read: {e}"))?;
    let path = root
        .join(&relative)
        .canonicalize()
        .map_err(|e| format!("{relative} cannot be read: {e}"))?;
    if !path.starts_with(&scripts) {
        return Err(format!(
            "{relative} is a link to {}, outside {SCRIPTS}",
            path.display()
        ));
    }
    let tracked = crate::git::ls_files(root, &relative)
        .map_err(|e| format!("whether git tracks {relative} could not be asked: {e}"))?;
    if !tracked.iter().any(|f| f == &relative) {
        return Err(format!(
            "{relative} is not tracked by git; a script runs only once it is committed for review"
        ));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{relative}: {e}"))?;
    Ok(Source { relative, text })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::process::Command;

    /// A git repository with the given files under the scripts directory, all of them added.
    pub(crate) fn tracked(dir: &Path, scripts: &[(&str, &str)]) {
        git(dir, &["init", "-q"]);
        for (name, body) in scripts {
            let path = dir.join(SCRIPTS).join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        git(dir, &["add", "-A"]);
    }

    pub(crate) fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    }

    fn refused(root: &Path, name: &str) -> String {
        resolve(root, name).expect_err(name)
    }

    #[test]
    fn a_tracked_script_resolves_by_its_name_with_or_without_its_extension() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1"), ("nested/b-c_1.rhai", "2")]);
        let a = resolve(dir.path(), "a").unwrap();
        assert_eq!(a.relative, ".ai/repo/scripts/a.rhai");
        assert_eq!(resolve(dir.path(), "a.rhai").unwrap(), a);
        let b = resolve(dir.path(), "nested/b-c_1").unwrap();
        assert_eq!(b.relative, ".ai/repo/scripts/nested/b-c_1.rhai");
        assert_eq!(b.text, "2");
    }

    #[test]
    fn a_name_that_leaves_the_scripts_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1")]);
        assert!(refused(dir.path(), "../scripts/a").contains("\"..\""));
        assert!(refused(dir.path(), "./a").contains("\".\""));
        assert!(refused(dir.path(), "/etc/passwd").contains("absolute"));
        assert!(refused(dir.path(), "\\a").contains("absolute"));
    }

    #[test]
    fn another_extension_or_a_strange_name_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1"), ("a.sh", "echo")]);
        assert!(refused(dir.path(), "a.sh").contains("not a .rhai script"));
        assert!(refused(dir.path(), "a.rhai.rhai").contains("not a .rhai script"));
        assert!(refused(dir.path(), "*").contains("not a script name"));
        assert!(refused(dir.path(), "nested//a").contains("not a script name"));
        assert!(refused(dir.path(), "").contains("not a script name"));
    }

    #[test]
    fn a_missing_or_untracked_script_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1")]);
        let absent = refused(dir.path(), "absent");
        assert!(
            absent.contains(".ai/repo/scripts/absent.rhai cannot be read"),
            "{absent}"
        );
        // a repository with no scripts directory names the directory, not the file
        let bare = tempfile::tempdir().unwrap();
        let none = refused(bare.path(), "a");
        assert!(
            none.starts_with(".ai/repo/scripts cannot be read"),
            "{none}"
        );
        std::fs::write(dir.path().join(SCRIPTS).join("new.rhai"), "1").unwrap();
        let why = refused(dir.path(), "new");
        assert!(why.contains("not tracked by git"), "{why}");
    }

    #[test]
    fn a_tracked_script_that_is_not_text_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1")]);
        std::fs::write(dir.path().join(SCRIPTS).join("a.rhai"), [0xff, 0xfe]).unwrap();
        let why = refused(dir.path(), "a");
        assert!(why.contains("valid UTF-8"), "{why}");
    }

    #[test]
    fn outside_a_git_repository_nothing_is_tracked_and_nothing_runs() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(SCRIPTS).join("a.rhai");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "1").unwrap();
        let why = refused(dir.path(), "a");
        assert!(why.contains("could not be asked"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn a_tracked_link_leaving_the_scripts_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        tracked(dir.path(), &[("a.rhai", "1")]);
        std::fs::write(dir.path().join("outside.rhai"), "40 + 2").unwrap();
        std::os::unix::fs::symlink(
            dir.path().join("outside.rhai"),
            dir.path().join(SCRIPTS).join("link.rhai"),
        )
        .unwrap();
        git(dir.path(), &["add", "-A"]);
        let why = refused(dir.path(), "link");
        assert!(why.contains("outside .ai/repo/scripts"), "{why}");
    }
}
