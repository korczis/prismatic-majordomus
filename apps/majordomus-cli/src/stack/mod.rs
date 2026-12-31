//! The `stack` module: the repository's one stack, measured against the Python it still
//! carries (the intent `one-stack-no-python-full-coverage`, the owner's order of 2026-12-25).
//!
//! One judgement, [`check`]: every tracked or committable file that is Python — a `.py`
//! file, or a script, library, hook, workflow, recipe or test case that invokes `python`
//! or `python3` — must be recorded in `.ai/repo/python-baseline.txt`, and every record there
//! must still name a file that carries Python. The baseline is written once from the tree
//! and then only shrinks: a file that gains Python is refused, and a file that lost it is
//! refused until its line is removed, so the removal is a deliberate act the diff shows.
//!
//! Files under [`FIXTURES`] are the declared exception: a foreign Python project the
//! economics acceptance tests exercise as their subject. They are not units, not findings
//! and not baseline lines.
//!
//! ```
//! use majordomus_cli::stack::{is_fixture, governed, invokes_python};
//! assert!(is_fixture("test/fixtures/economics/ledgerlite/ledgerlite/cli.py"));
//! assert!(governed("scripts/ci/link-check"));
//! assert!(!governed("docs/HANDBOOK.md"));
//! assert!(invokes_python(b"exec python3 - <<'PY'\n"));
//! assert!(!invokes_python(b"# python is not used here\n"));
//! ```

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::order::{canonical, OrderKey, Ordered};

/// The baseline, relative to the repository root.
pub const BASELINE: &str = ".ai/repo/python-baseline.txt";

/// The directories and files whose text is read for a `python` invocation. A `.py` file
/// anywhere in the tree is a unit by its name alone.
pub const GOVERNED: &[&str] = &[
    "bin/",
    "lib/",
    "scripts/",
    "share/",
    ".githooks/",
    ".github/",
    ".claude/hooks/",
    "test/cases/",
    "test/lib.sh",
    "test/run.sh",
    "justfile",
    ".just/",
    "handbook/",
];

/// The declared exception: a foreign Python project kept as a test subject.
pub const FIXTURES: &[&str] = &["test/fixtures/economics/"];

/// How many bytes of a governed file are read for an invocation.
const READ_BYTES: u64 = 1 << 20;

/// Is `path` under one of the [`FIXTURES`], the foreign Python project kept as a test
/// subject? Such a file is neither a unit nor a finding, and needs no baseline line.
///
/// ```
/// use majordomus_cli::stack::is_fixture;
/// assert!(is_fixture("test/fixtures/economics/ledgerlite/setup.py"));
/// assert!(!is_fixture("scripts/report.py"));
/// ```
pub fn is_fixture(path: &str) -> bool {
    FIXTURES.iter().any(|p| path.starts_with(p))
}

/// Is `path` a file whose text is read for an invocation? The [`GOVERNED`] entries that end
/// in `/` cover everything below them; the others name one file.
///
/// ```
/// use majordomus_cli::stack::governed;
/// assert!(governed("lib/doctor.sh"));
/// assert!(governed("justfile"));
/// assert!(!governed("README.md"));
/// ```
pub fn governed(path: &str) -> bool {
    GOVERNED
        .iter()
        .any(|p| path == p.trim_end_matches('/') || path.starts_with(p))
}

/// Does this text invoke Python? A word `python` or `python3` outside a comment line, as a
/// shell, a workflow step or a recipe would run it. A comment that names Python is not an
/// invocation; a quoted word that names it (`"python"` in a list of languages) is read as
/// one, because a check that guesses at quoting is a check that can be fooled by quoting.
///
/// ```
/// use majordomus_cli::stack::invokes_python;
/// assert!(invokes_python(b"python3 -c 'print(1)'\n"));
/// assert!(invokes_python(b"for l in \"python\" \"rust\"; do\n"));
/// assert!(!invokes_python(b"  # python3 ran here once\n"));
/// assert!(!invokes_python(b"jq . python-baseline.txt\n"));
/// ```
pub fn invokes_python(text: &[u8]) -> bool {
    String::from_utf8_lossy(text)
        .lines()
        .any(line_invokes_python)
}

fn line_invokes_python(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        return false;
    }
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(at) = line[from..].find("python") {
        let start = from + at;
        let end = start + "python".len();
        let before_ok = start == 0 || !is_word(bytes[start - 1]);
        let mut after = end;
        if after < bytes.len() && bytes[after] == b'3' {
            after += 1;
        }
        let after_ok = after >= bytes.len() || !is_word(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
        from = end;
    }
    false
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.'
}

/// One file that carries Python, why it counts as one, and whether the baseline already
/// records it. A unit that is not recorded is a `python.new` finding.
///
/// ```
/// use majordomus_cli::stack::PythonUnit;
/// let unit = PythonUnit {
///     path: "scripts/report.py".into(),
///     kind: "file".into(),
///     recorded: false,
/// };
/// let json = serde_json::to_value(&unit).unwrap();
/// assert_eq!(json["kind"], "file");
/// assert_eq!(json["recorded"], false);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PythonUnit {
    /// The file, relative to the repository root.
    pub path: String,
    /// `file` for a `.py` file, `invocation` for a governed file that runs Python.
    pub kind: String,
    /// Whether the baseline records it.
    pub recorded: bool,
}

impl Ordered for PythonUnit {
    fn order_key(&self) -> OrderKey<'_> {
        OrderKey::plain(&self.path, &self.path)
    }
}

/// One thing the check refuses, with what to do about it.
///
/// ```
/// use majordomus_cli::stack::{parse, PythonFinding};
/// let (_, findings): (_, Vec<PythonFinding>) = parse("two words\n");
/// assert_eq!(findings[0].code, "python.malformed");
/// assert_eq!(findings[0].line, Some(1));
/// assert!(!findings[0].remedy.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PythonFinding {
    /// `python.new` (a unit the baseline does not record), `python.stale` (a record whose
    /// file no longer carries Python), `python.fixture` (a record under the fixture, which
    /// needs none) or `python.malformed` (a baseline line that is not a path).
    pub code: String,
    /// The file the finding is about: the unit, or the baseline itself.
    pub path: String,
    /// The baseline line the finding is about, when it is about one.
    pub line: Option<usize>,
    /// What is wrong, in a sentence.
    pub message: String,
    /// What to do about it.
    pub remedy: String,
}

impl Ordered for PythonFinding {
    fn order_key(&self) -> OrderKey<'_> {
        OrderKey::grouped(&self.path, &self.code, &self.message)
    }
}

/// The verdict of one check of the tree. A tree that could not be measured does not pass,
/// and says why.
///
/// ```
/// use majordomus_cli::stack::{check, PythonReport};
/// let no_repository = tempfile::tempdir().unwrap();
/// let report: PythonReport = check(no_repository.path());
/// assert!(!report.measured);
/// assert!(!report.passes);
/// assert!(report.reason.is_some());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PythonReport {
    /// Whether the tree could be measured at all. `false` is not a pass.
    pub measured: bool,
    /// Why the tree could not be measured, when it could not.
    pub reason: Option<String>,
    /// The baseline read, relative to the repository root.
    pub baseline: String,
    /// Whether the baseline exists; absent, every unit is new.
    pub baseline_present: bool,
    /// The directories whose text is read for an invocation.
    pub governed: Vec<String>,
    /// The declared exception.
    pub fixtures: Vec<String>,
    /// Every file that carries Python outside the fixture, in canonical order.
    pub units: Vec<PythonUnit>,
    /// How many `.py` files the fixture holds; context, never a finding.
    pub fixture_files: usize,
    /// Every finding, in canonical order. Empty is the passing answer.
    pub findings: Vec<PythonFinding>,
    /// `true` when the tree was measured and nothing was found.
    pub passes: bool,
}

fn unmeasured(reason: String) -> PythonReport {
    PythonReport {
        measured: false,
        reason: Some(reason),
        baseline: BASELINE.into(),
        baseline_present: false,
        governed: GOVERNED.iter().map(|s| s.to_string()).collect(),
        fixtures: FIXTURES.iter().map(|s| s.to_string()).collect(),
        units: Vec::new(),
        fixture_files: 0,
        findings: Vec::new(),
        passes: false,
    }
}

/// Every file git would commit: tracked, plus untracked files no ignore rule excludes.
fn committable(root: &Path) -> Result<BTreeSet<String>, String> {
    let out = crate::git::read_only(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect())
}

/// Every unit of `root`, and how many `.py` files the fixture holds. An untracked file that
/// no ignore rule excludes counts, because the next commit could carry it.
///
/// ```
/// use majordomus_cli::stack::enumerate;
/// let repo = tempfile::tempdir().unwrap();
/// let init = std::process::Command::new("git")
///     .args(["init", "-q"])
///     .current_dir(repo.path())
///     .status()
///     .unwrap();
/// assert!(init.success());
/// std::fs::write(repo.path().join("report.py"), "print(1)\n").unwrap();
/// let (units, fixture_files) = enumerate(repo.path()).unwrap();
/// assert_eq!(units[0].path, "report.py");
/// assert_eq!((units.len(), fixture_files), (1, 0));
/// ```
pub fn enumerate(root: &Path) -> Result<(Vec<PythonUnit>, usize), String> {
    let mut units = Vec::new();
    let mut fixture_files = 0;
    for path in committable(root)? {
        let full = root.join(&path);
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        if path.ends_with(".py") {
            if is_fixture(&path) {
                fixture_files += 1;
            } else {
                units.push(PythonUnit {
                    path,
                    kind: "file".into(),
                    recorded: false,
                });
            }
            continue;
        }
        if !governed(&path) || is_fixture(&path) {
            continue;
        }
        let mut text = Vec::new();
        let _ = std::fs::File::open(&full)
            .and_then(|file| file.take(READ_BYTES).read_to_end(&mut text));
        if invokes_python(&text) {
            units.push(PythonUnit {
                path,
                kind: "invocation".into(),
                recorded: false,
            });
        }
    }
    canonical(&mut units);
    Ok((units, fixture_files))
}

/// The paths a baseline's text records, each with its line, and a finding for every line
/// that is not one.
///
/// ```
/// use majordomus_cli::stack::parse;
/// let (records, findings) = parse("# a comment\nscripts/report.py\n/absolute\n");
/// assert_eq!(records, [(2, "scripts/report.py".to_string())]);
/// assert_eq!(findings.len(), 1);
/// assert_eq!(findings[0].line, Some(3));
/// ```
pub fn parse(text: &str) -> (Vec<(usize, String)>, Vec<PythonFinding>) {
    let mut records = Vec::new();
    let mut findings = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains(char::is_whitespace) || line.starts_with('/') || line.contains("..") {
            findings.push(PythonFinding {
                code: "python.malformed".into(),
                path: BASELINE.into(),
                line: Some(number),
                message: format!("line {number} is not a repository-relative path: {line:?}"),
                remedy: "one path per line, relative to the repository root, no spaces".into(),
            });
            continue;
        }
        records.push((number, line.to_string()));
    }
    (records, findings)
}

/// The baseline's text for these units: what `--write-baseline` writes.
///
/// ```
/// use majordomus_cli::stack::{baseline_text, parse, PythonUnit};
/// let unit = PythonUnit {
///     path: "scripts/report.py".into(),
///     kind: "file".into(),
///     recorded: true,
/// };
/// let (records, findings) = parse(&baseline_text(&[unit]));
/// assert_eq!(records[0].1, "scripts/report.py");
/// assert!(findings.is_empty());
/// ```
pub fn baseline_text(units: &[PythonUnit]) -> String {
    let mut out = String::new();
    out.push_str(
        "# The files that still carry Python: every .py outside the declared fixture, and\n",
    );
    out.push_str(
        "# every script, library, hook, workflow, recipe or test case that invokes python.\n",
    );
    out.push_str("#\n");
    out.push_str(
        "# Written by `majordomus stack check --write-baseline`; never by hand. The set may\n",
    );
    out.push_str(
        "# only shrink: a file that gains Python is refused, and a file that lost it is\n",
    );
    out.push_str(
        "# refused until its line goes, so every removal is a deliberate act the diff shows\n",
    );
    out.push_str(
        "# (intent one-stack-no-python-full-coverage; the owner's order of 2026-12-25).\n",
    );
    for u in units {
        out.push_str(&u.path);
        out.push('\n');
    }
    out
}

/// Measure `root` against its [`BASELINE`]: a unit the baseline does not record is refused,
/// and so is a record whose file no longer carries Python, so the set only shrinks.
///
/// ```
/// use majordomus_cli::stack::check;
/// let repo = tempfile::tempdir().unwrap();
/// let init = std::process::Command::new("git")
///     .args(["init", "-q"])
///     .current_dir(repo.path())
///     .status()
///     .unwrap();
/// assert!(init.success());
/// assert!(check(repo.path()).passes);
///
/// std::fs::write(repo.path().join("report.py"), "print(1)\n").unwrap();
/// let report = check(repo.path());
/// assert!(report.measured && !report.passes);
/// assert_eq!(report.findings[0].code, "python.new");
/// ```
pub fn check(root: &Path) -> PythonReport {
    let (mut units, fixture_files) = match enumerate(root) {
        Ok(found) => found,
        Err(reason) => return unmeasured(reason),
    };
    let baseline_path = root.join(BASELINE);
    let (baseline_present, text) = match std::fs::read_to_string(&baseline_path) {
        Ok(text) => (true, text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, String::new()),
        Err(e) => return unmeasured(format!("{BASELINE}: {e}")),
    };
    let (records, mut findings) = parse(&text);
    let recorded: BTreeSet<&str> = records.iter().map(|(_, p)| p.as_str()).collect();
    for u in &mut units {
        u.recorded = recorded.contains(u.path.as_str());
        if !u.recorded {
            findings.push(PythonFinding {
                code: "python.new".into(),
                path: u.path.clone(),
                line: None,
                message: match u.kind.as_str() {
                    "file" => "a Python file the baseline does not record".into(),
                    _ => "invokes python, and the baseline does not record it".into(),
                },
                remedy: "write it in Rust, Rhai or WASM, or route the JSON through jq or the executable; \
                         Python is not added to this repository (intent one-stack-no-python-full-coverage)"
                    .into(),
            });
        }
    }
    let present: BTreeSet<&str> = units.iter().map(|u| u.path.as_str()).collect();
    let mut seen = BTreeSet::new();
    for (line, path) in &records {
        if !seen.insert(path.as_str()) {
            findings.push(PythonFinding {
                code: "python.malformed".into(),
                path: BASELINE.into(),
                line: Some(*line),
                message: format!("{path} is recorded twice"),
                remedy: "keep one line".into(),
            });
            continue;
        }
        if is_fixture(path) {
            findings.push(PythonFinding {
                code: "python.fixture".into(),
                path: BASELINE.into(),
                line: Some(*line),
                message: format!("{path} is under the declared fixture, which needs no record"),
                remedy: "remove the line".into(),
            });
        } else if !present.contains(path.as_str()) {
            findings.push(PythonFinding {
                code: "python.stale".into(),
                path: path.clone(),
                line: Some(*line),
                message: "recorded in the baseline, and no longer carries Python".into(),
                remedy: format!(
                    "remove its line from {BASELINE}: the set only shrinks, deliberately"
                ),
            });
        }
    }
    canonical(&mut findings);
    let passes = findings.is_empty();
    PythonReport {
        measured: true,
        reason: None,
        baseline: BASELINE.into(),
        baseline_present,
        governed: GOVERNED.iter().map(|s| s.to_string()).collect(),
        fixtures: FIXTURES.iter().map(|s| s.to_string()).collect(),
        units,
        fixture_files,
        findings,
        passes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("git runs")
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        dir
    }

    fn write(root: &Path, path: &str, body: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, body).unwrap();
    }

    #[test]
    fn an_invocation_is_a_word_outside_a_comment() {
        assert!(invokes_python(b"exec python3 - <<'PY'\n"));
        assert!(invokes_python(b"  python -m http.server\n"));
        assert!(invokes_python(b"run: python3 -c 'import yaml'\n"));
        assert!(!invokes_python(b"# python3 would do it, but jq does\n"));
        assert!(!invokes_python(b"the pythonic way\n"));
        assert!(!invokes_python(b"ipython notebook\n"));
        assert!(!invokes_python(b"python3.11-dev\n"));
        assert!(!invokes_python(b"nothing here\n"));
    }

    #[test]
    fn the_tree_is_enumerated_from_what_git_would_commit_and_the_fixture_is_counted_apart() {
        let dir = repo();
        let root = dir.path();
        write(root, "handbook/build.py", "print(1)\n");
        write(
            root,
            "scripts/ci/link-check",
            "#!/usr/bin/env bash\nexec python3 - <<'PY'\nPY\n",
        );
        write(
            root,
            "scripts/ci/clean",
            "#!/usr/bin/env bash\njq . x.json\n",
        );
        write(
            root,
            "docs/NOTE.md",
            "python3 is mentioned, and docs are not governed\n",
        );
        write(
            root,
            "test/fixtures/economics/ledgerlite/cli.py",
            "print(2)\n",
        );
        write(root, "test/fixtures/economics/run.sh", "python3 cli.py\n");
        write(root, "scripts/ignored", "python3 x\n");
        write(root, ".gitignore", "scripts/ignored\n");

        let (units, fixture_files) = enumerate(root).expect("a work tree is enumerable");
        let paths: Vec<(&str, &str)> = units
            .iter()
            .map(|u| (u.path.as_str(), u.kind.as_str()))
            .collect();
        assert_eq!(
            paths,
            [
                ("handbook/build.py", "file"),
                ("scripts/ci/link-check", "invocation")
            ]
        );
        assert_eq!(fixture_files, 1);
    }

    #[test]
    fn without_a_baseline_every_unit_is_new_and_the_check_refuses() {
        let dir = repo();
        let root = dir.path();
        write(root, "scripts/x", "python3 -c 1\n");
        let report = check(root);
        assert!(report.measured);
        assert!(!report.baseline_present);
        assert!(!report.passes);
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].code, "python.new");
        assert_eq!(report.findings[0].path, "scripts/x");
    }

    #[test]
    fn a_written_baseline_passes_and_only_shrinks() {
        let dir = repo();
        let root = dir.path();
        write(root, "scripts/x", "python3 -c 1\n");
        write(root, "handbook/b.py", "pass\n");
        let (units, _) = enumerate(root).unwrap();
        write(root, BASELINE, &baseline_text(&units));
        let report = check(root);
        assert!(report.passes, "{:?}", report.findings);
        assert!(report.units.iter().all(|u| u.recorded));

        // a new invocation is refused
        write(root, "scripts/y", "python -m json.tool\n");
        let report = check(root);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(codes, ["python.new"]);
        assert_eq!(report.findings[0].path, "scripts/y");
        std::fs::remove_file(root.join("scripts/y")).unwrap();

        // a file that lost its Python is refused until its line goes: the header is seven
        // lines, handbook/b.py is the eighth and scripts/x the ninth
        write(root, "scripts/x", "jq -c 1\n");
        let report = check(root);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(codes, ["python.stale"]);
        assert_eq!(report.findings[0].line, Some(9));
        let (units, _) = enumerate(root).unwrap();
        write(root, BASELINE, &baseline_text(&units));
        assert!(check(root).passes);
    }

    #[test]
    fn a_baseline_line_that_is_not_a_path_or_is_the_fixtures_is_a_finding() {
        let dir = repo();
        let root = dir.path();
        write(root, "handbook/b.py", "pass\n");
        write(
            root,
            BASELINE,
            "# header\nhandbook/b.py\nhandbook/b.py\ntest/fixtures/economics/x.py\n/abs path\n",
        );
        let report = check(root);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(
            codes,
            ["python.fixture", "python.malformed", "python.malformed"]
        );
        assert!(!report.passes);
    }

    /// What git lists and the work tree does not hold as a file is no unit: a tracked file
    /// that was deleted, and a link, whose target is judged under its own path.
    #[cfg(unix)]
    #[test]
    fn a_deleted_file_and_a_link_are_no_units_and_a_new_python_file_is_refused() {
        let dir = repo();
        let root = dir.path();
        write(root, "handbook/gone.py", "pass\n");
        write(root, "handbook/b.py", "pass\n");
        git(root, &["add", "handbook/gone.py"]);
        std::fs::remove_file(root.join("handbook/gone.py")).unwrap();
        std::os::unix::fs::symlink("b.py", root.join("handbook/link.py")).unwrap();
        let report = check(root);
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        assert_eq!(report.findings[0].path, "handbook/b.py");
        assert!(report.findings[0].message.starts_with("a Python file "));
    }

    /// A path no process can be given: git is never started, and that is an error, not an
    /// empty tree.
    #[test]
    fn a_tree_git_cannot_be_asked_about_is_an_error() {
        let refused = enumerate(Path::new("no\0path")).unwrap_err();
        assert!(refused.starts_with("cannot run git: "), "{refused}");
    }

    #[test]
    fn a_tree_that_is_not_a_repository_is_not_measured_and_does_not_pass() {
        let dir = tempfile::tempdir().unwrap();
        let report = check(dir.path());
        assert!(!report.measured);
        assert!(!report.passes);
        assert!(report.reason.is_some());
    }
}
