//! Where this repository still runs Python, held to a list that only shrinks.
//!
//! The owner ruled Python out on 2026-12-25: new logic is typed Rust, a Rhai script over typed
//! capabilities (ADR 0069), or Rust compiled to WebAssembly for a browser. What is already
//! there is counted per file in [`BASELINE`], and [`judge`] refuses every way that list could
//! stop shrinking: a file that uses Python and is not on it, a file that uses more of it than
//! its record says, a record that says more than the file does, and a record whose file no
//! longer uses any.
//!
//! A **use** is a line of code that names `python` or `python3`, or a `.py` file itself, once.
//! Comments and prose are not uses. In Rust only a program that is started counts, because the
//! executable reads other repositories' languages by name and runs none of them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::order::{canonical, OrderKey, Ordered};

/// The tracked baseline, relative to the repository root: one JSON record per line.
pub(crate) const BASELINE: &str = ".ai/repo/automation/python.jsonl";

/// Where code lives. Documentation, records and generated site data are not read.
pub(crate) const ROOTS: &[&str] = &[
    ".claude",
    ".githooks",
    ".github",
    ".just",
    "apps",
    "bin",
    "handbook",
    "justfile",
    "lib",
    "scripts",
    "share",
    "site/static/install.sh",
    "test",
];

/// Files that are prose or data wherever they lie.
const PROSE: &[&str] = &["md", "in", "json", "jsonl", "tsv", "svg", "lock", "html"];

/// What to do instead, the remedy of every finding about a use.
const INSTEAD: &str = "write it as a typed capability in Rust, a Rhai script over typed \
                       capabilities (ADR 0069), or Rust compiled to WebAssembly";

/// One file that uses Python, as the baseline declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PythonRecord {
    /// The file, relative to the repository root.
    pub unit: String,
    /// How many uses it may hold: exactly as many as it does.
    pub uses: usize,
    /// Why it is still Python.
    pub why: String,
    /// What replaces it.
    pub removal: String,
}

/// One thing the check refuses, with what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct PythonFinding {
    /// The file the finding is about, or the baseline itself.
    pub path: String,
    /// `python.new`, `python.grew`, `python.slack`, `python.stale`, `python.unexplained`,
    /// `python.duplicate`, `python.out_of_order` or `python.malformed`.
    pub code: String,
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

/// The verdict of one check of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PythonReport {
    /// Whether the tree could be read at all. `false` is not a pass.
    pub measured: bool,
    /// Why the tree could not be read, when it could not.
    pub reason: Option<String>,
    /// The baseline read, relative to the repository root.
    pub baseline: String,
    /// Every use in the tree together.
    pub uses: usize,
    /// The files that still use Python, by path, with why and what replaces each.
    pub units: Vec<PythonRecord>,
    /// Every finding, by path. Empty is the passing answer.
    pub findings: Vec<PythonFinding>,
    /// `true` when the tree was read and nothing was found.
    pub passes: bool,
}

/// How many uses of Python the text of `path` holds.
pub(crate) fn uses(path: &str, text: &str) -> usize {
    if path.ends_with(".py") {
        return 1;
    }
    let rust = path.ends_with(".rs");
    text.lines()
        .enumerate()
        .filter(|(at, line)| {
            let code = line.trim_start();
            if rust {
                return !code.starts_with("//") && code.contains("Command::new(\"python");
            }
            let shebang = *at == 0 && code.starts_with("#!");
            let comment = code.starts_with('#') || code.starts_with("//");
            (shebang || !comment) && names_python(before_comment(line, shebang))
        })
        .count()
}

/// The line up to a trailing ` #` comment; a shebang is code to its end.
fn before_comment(line: &str, shebang: bool) -> &str {
    match line.find(" #") {
        Some(at) if !shebang => &line[..at],
        _ => line,
    }
}

/// Whether `python` or `python3` stands in `code` as a word of its own.
fn names_python(code: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    code.match_indices("python").any(|(at, found)| {
        let rest = &code[at + found.len()..];
        let rest = rest.strip_prefix('3').unwrap_or(rest);
        !code[..at].ends_with(word) && !rest.starts_with(word)
    })
}

/// The records of a baseline's text, and a finding for every line that is not one.
pub(crate) fn parse(text: &str) -> (Vec<PythonRecord>, Vec<PythonFinding>) {
    let mut records = Vec::new();
    let mut findings = Vec::new();
    for (at, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        match serde_json::from_str(line) {
            Ok(record) => records.push(record),
            Err(e) => findings.push(finding(
                "python.malformed",
                BASELINE,
                format!("line {} is not a record: {e}", at + 1),
                "write one JSON object per line with `unit`, `uses`, `why` and `removal`",
            )),
        }
    }
    (records, findings)
}

fn finding(code: &str, path: &str, message: String, remedy: &str) -> PythonFinding {
    PythonFinding {
        path: path.into(),
        code: code.into(),
        message,
        remedy: remedy.into(),
    }
}

/// What stands between the uses found in the tree and the baseline that allows them.
pub(crate) fn judge(
    found: &BTreeMap<String, usize>,
    records: &[PythonRecord],
) -> Vec<PythonFinding> {
    let mut findings = Vec::new();
    let mut seen = BTreeSet::new();
    for (at, r) in records.iter().enumerate() {
        let unit = r.unit.as_str();
        if !seen.insert(unit) {
            findings.push(finding(
                "python.duplicate",
                unit,
                format!("{unit} has more than one record"),
                "keep one record per file",
            ));
        } else if at > 0 && records[at - 1].unit.as_str() > unit {
            findings.push(finding(
                "python.out_of_order",
                unit,
                format!("{unit} stands after {}", records[at - 1].unit),
                "keep the records sorted by `unit`",
            ));
        }
        if r.why.trim().is_empty() || r.removal.trim().is_empty() {
            findings.push(finding(
                "python.unexplained",
                unit,
                format!("{unit} does not say why it is Python and what replaces it"),
                "fill in `why` and `removal`",
            ));
        }
        let now = found.get(unit).copied().unwrap_or(0);
        if now == 0 {
            findings.push(finding(
                "python.stale",
                unit,
                format!("{unit} uses no Python any more"),
                "delete its record: the list only shrinks",
            ));
        } else if now < r.uses {
            findings.push(finding(
                "python.slack",
                unit,
                format!("{unit} holds {now} use(s) and its record allows {}", r.uses),
                "lower `uses` to what the file holds: the list only shrinks",
            ));
        } else if now > r.uses {
            findings.push(finding(
                "python.grew",
                unit,
                format!("{unit} holds {now} use(s) and its record allows {}", r.uses),
                INSTEAD,
            ));
        }
    }
    for (path, n) in found.iter().filter(|(p, _)| !seen.contains(p.as_str())) {
        findings.push(finding(
            "python.new",
            path,
            format!("{path} uses Python ({n} use(s)), and nothing new does"),
            INSTEAD,
        ));
    }
    canonical(&mut findings);
    findings
}

/// Every file under [`ROOTS`] that uses Python, with how many times.
fn measure(root: &Path) -> Result<BTreeMap<String, usize>, String> {
    let mut found = BTreeMap::new();
    for path in super::files(root, ROOTS)? {
        let extension = Path::new(&path).extension().and_then(|e| e.to_str());
        let full = root.join(&path);
        let plain = std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file());
        if !plain || extension.is_some_and(|e| PROSE.contains(&e)) {
            continue;
        }
        // a file that is not text holds no line of code
        let text = std::fs::read(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        let n = std::str::from_utf8(&text).map_or(0, |t| uses(&path, t));
        if n > 0 {
            found.insert(path, n);
        }
    }
    Ok(found)
}

/// Measure the tree at `root` against its baseline. A repository without one allows nothing.
pub(crate) fn check(root: &Path) -> PythonReport {
    let read = measure(root).and_then(|found| match std::fs::read_to_string(root.join(BASELINE)) {
        Ok(text) => Ok((found, text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((found, String::new())),
        Err(e) => Err(format!("cannot read {BASELINE}: {e}")),
    });
    let baseline = BASELINE.to_string();
    match read {
        Err(reason) => PythonReport {
            measured: false,
            reason: Some(reason),
            baseline,
            uses: 0,
            units: Vec::new(),
            findings: Vec::new(),
            passes: false,
        },
        Ok((found, text)) => {
            let (units, mut findings) = parse(&text);
            findings.extend(judge(&found, &units));
            PythonReport {
                measured: true,
                reason: None,
                baseline,
                uses: found.values().sum(),
                units,
                passes: findings.is_empty(),
                findings,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn record(unit: &str, uses: usize) -> PythonRecord {
        PythonRecord {
            unit: unit.into(),
            uses,
            why: "it was here first".into(),
            removal: "a capability".into(),
        }
    }

    fn found(files: &[(&str, usize)]) -> BTreeMap<String, usize> {
        files.iter().map(|(p, n)| (p.to_string(), *n)).collect()
    }

    fn codes(findings: &[PythonFinding]) -> Vec<&str> {
        findings.iter().map(|f| f.code.as_str()).collect()
    }

    #[test]
    fn a_use_is_a_line_of_code_that_names_it_and_never_prose() {
        let sh = "#!/usr/bin/env python3\n# python3 is not run\nx=$(python3 -c 'y')\n\
                  echo ok # python\nmypython3 x\npython3x\npython_3\nexec python - <<PY\n";
        assert_eq!(uses("scripts/a", sh), 3);
        assert_eq!(uses("handbook/a.py", "print(1)\nprint(2)\n"), 1);
        let rs = "// Command::new(\"python3\")\nlet l = \"python\";\nCommand::new(\"python3\");\n";
        assert_eq!(uses("apps/a.rs", rs), 1);
        assert_eq!(uses("scripts/a.mjs", "// python3\nconst a = 1;\n"), 0);
    }

    #[test]
    fn a_tree_that_matches_its_baseline_passes() {
        assert_eq!(judge(&found(&[("a", 2)]), &[record("a", 2)]), vec![]);
    }

    #[test]
    fn every_way_the_list_could_stop_shrinking_is_refused_by_name() {
        let tree = found(&[("grew", 3), ("new", 1), ("slack", 1)]);
        let list = [record("gone", 1), record("grew", 2), record("slack", 2)];
        let findings = judge(&tree, &list);
        assert_eq!(
            codes(&findings),
            ["python.stale", "python.grew", "python.new", "python.slack"]
        );
        assert!(findings[2].remedy.contains("Rhai"), "{findings:?}");
    }

    #[test]
    fn a_record_is_single_sorted_and_says_why() {
        let tree = found(&[("a", 1), ("b", 1)]);
        let mut silent = record("a", 1);
        silent.why = " ".into();
        let findings = judge(&tree, &[record("b", 1), silent, record("b", 1)]);
        assert_eq!(
            codes(&findings),
            [
                "python.out_of_order",
                "python.unexplained",
                "python.duplicate"
            ]
        );
        let (records, bad) = parse("{\"unit\":\"a\"}\n\n");
        assert!(records.is_empty());
        assert_eq!(codes(&bad), ["python.malformed"]);
    }

    #[test]
    fn a_tree_is_read_as_git_would_commit_it() {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        assert!(!check(root).measured, "no work tree is not a pass");
        let git = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status();
        assert!(git.expect("git").success());
        for (path, text) in [
            ("scripts/old", "python3 -c 1\n"),
            ("scripts/readme.md", "python3\n"),
            ("docs/a", "python3\n"),
        ] {
            let full = root.join(path);
            std::fs::create_dir_all(full.parent().expect("a parent")).expect("directories");
            std::fs::write(full, text).expect("a file");
        }
        std::fs::write(root.join("scripts/bin"), [0xff, 0xfe]).expect("bytes");
        let bare = check(root);
        assert_eq!(codes(&bare.findings), ["python.new"], "{bare:?}");
        assert_eq!((bare.uses, bare.passes), (1, false));

        let line = serde_json::to_string(&record("scripts/old", 1)).expect("a record");
        let baseline = root.join(BASELINE);
        std::fs::create_dir_all(baseline.parent().expect("a parent")).expect("directories");
        std::fs::write(&baseline, line).expect("the baseline");
        assert!(check(root).passes);

        std::fs::remove_file(&baseline).expect("removed");
        std::fs::create_dir(&baseline).expect("a directory in its place");
        assert!(check(root).reason.is_some_and(|r| r.contains(BASELINE)));
    }

    proptest! {
        /// Whatever the tree holds, the baseline written from it passes, and one use more or
        /// one less in any file does not.
        #[test]
        fn a_baseline_of_the_tree_passes_and_any_drift_from_it_does_not(
            files in proptest::collection::btree_map("[a-z]{1,6}", 1usize..9, 1..12),
            pick in any::<proptest::sample::Index>(),
            grow in any::<bool>(),
        ) {
            let list: Vec<_> = files.iter().map(|(p, n)| record(p, *n)).collect();
            prop_assert_eq!(judge(&files, &list), vec![]);
            let mut drifted = files.clone();
            let path = pick.get(&list).unit.clone();
            if let Some(n) = drifted.get_mut(&path) {
                *n = if grow { *n + 1 } else { *n - 1 };
            }
            prop_assert_eq!(judge(&drifted, &list).len(), 1);
        }

        /// No text makes the counter fail, and it never counts more lines than there are.
        #[test]
        fn counting_never_fails_and_never_exceeds_the_lines(text in "(?s).{0,200}") {
            prop_assert!(uses("scripts/a", &text) <= text.lines().count());
        }
    }
}
