//! `majordomus stack`: the one-stack gate at the command line. `check` renders the report of
//! [`crate::stack::check`], the one judgement `stack.check` serves, and exits 10 on a
//! finding, 12 when the tree could not be measured; `--write-baseline` first records today's
//! units in `.ai/repo/python-baseline.txt`, the deliberate act of accepting what the tree
//! carries.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use crate::app::App;
use crate::cli::{OutputFormat, StackArgs, StackCommand};
use crate::error::{Error, Result};
use crate::stack::{baseline_text, check, enumerate, PythonReport, BASELINE};

/// The exit code when a finding stands.
pub const EXIT_FINDINGS: u8 = 10;
/// The exit code when the tree could not be measured: not a pass.
pub const EXIT_UNMEASURED: u8 = 12;

/// Run `majordomus stack`.
pub fn run(args: StackArgs) -> Result<u8> {
    let StackCommand::Check { write_baseline } = args.command;
    let app = App::load(&args.repo)?;
    let root = Path::new(&app.context.index.repository.root);
    if write_baseline {
        write(root)?;
    }
    let report = check(root);
    let text = match args.format {
        OutputFormat::Json => format!("{:#}\n", json!(report)),
        OutputFormat::Text => rendered(&report),
    };
    std::io::stdout()
        .write_all(text.as_bytes())
        .map(|()| exit_code(&report))
        .map_err(Error::Transport)
}

/// The exit code a report earns.
fn exit_code(report: &PythonReport) -> u8 {
    if !report.measured {
        EXIT_UNMEASURED
    } else if report.passes {
        0
    } else {
        EXIT_FINDINGS
    }
}

/// Record today's units as the baseline.
fn write(root: &Path) -> Result<()> {
    let (units, _) = enumerate(root).map_err(|reason| Error::Protocol { reason })?;
    let path = root.join(BASELINE);
    std::fs::create_dir_all(path.parent().unwrap_or(root)).map_err(Error::Transport)?;
    std::fs::write(&path, baseline_text(&units)).map_err(Error::Transport)
}

/// The terminal rendering of one report: every finding with its remedy, then the verdict
/// with the population it is about.
fn rendered(report: &PythonReport) -> String {
    if !report.measured {
        return format!(
            "stack check: not measured: {}\n",
            report.reason.as_deref().unwrap_or("no reason given")
        );
    }
    let mut out = String::new();
    for f in &report.findings {
        let line = f.line.map(|l| format!(":{l}")).unwrap_or_default();
        out.push_str(&format!(
            "FAIL  {}  {}{line}  {}\n      remedy: {}\n",
            f.code, f.path, f.message, f.remedy
        ));
    }
    let files = report.units.iter().filter(|u| u.kind == "file").count();
    out.push_str(&format!(
        "{}    stack check: {} Python file(s) and {} invoking file(s) outside the fixture, {} recorded in {}{}, {} fixture file(s) counted apart, {} finding(s)\n",
        if report.passes { "OK" } else { "FAIL" },
        files,
        report.units.len() - files,
        report.units.iter().filter(|u| u.recorded).count(),
        report.baseline,
        if report.baseline_present { "" } else { " (absent)" },
        report.fixture_files,
        report.findings.len()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_code_follows_the_report() {
        let mut r = check(std::env::temp_dir().as_path());
        r.measured = false;
        assert_eq!(exit_code(&r), EXIT_UNMEASURED);
        r.measured = true;
        r.passes = false;
        assert_eq!(exit_code(&r), EXIT_FINDINGS);
        r.passes = true;
        assert_eq!(exit_code(&r), 0);
    }

    /// The lines a person reads: a tree that was not measured says why, a finding names its
    /// file, its line when it has one and its remedy, and the last line counts what was judged.
    #[test]
    fn a_person_reads_the_reason_every_finding_and_the_verdict() {
        let dir = tempfile::tempdir().unwrap();
        let mut unmeasured = check(dir.path());
        assert!(!unmeasured.measured, "no repository is there to read");
        let said = rendered(&unmeasured);
        assert!(said.starts_with("stack check: not measured: "), "{said}");
        unmeasured.reason = None;
        assert_eq!(
            rendered(&unmeasured),
            "stack check: not measured: no reason given\n"
        );

        repository(dir.path());
        let refused = rendered(&check(dir.path()));
        assert!(
            refused.contains("FAIL  python.new  scripts/x  "),
            "{refused}"
        );
        assert!(refused.contains("\n      remedy: "), "{refused}");
        assert!(refused.contains("(absent)"), "{refused}");
        assert!(refused.ends_with("1 finding(s)\n"), "{refused}");

        std::fs::write(dir.path().join(BASELINE), "scripts/x\nscripts/gone\n").unwrap();
        let stale = rendered(&check(dir.path()));
        assert!(
            stale.contains("FAIL  python.stale  scripts/gone:2  "),
            "{stale}"
        );
    }

    /// `--write-baseline` through the command itself, and what refuses it: a tree git does not
    /// hold, and a baseline that cannot be written or read.
    #[test]
    fn the_baseline_is_written_and_a_path_that_refuses_it_is_an_error() {
        let bare = tempfile::tempdir().unwrap();
        assert!(write(bare.path()).is_err(), "no repository, no baseline");
        let nowhere = bare.path().join("nowhere");
        assert!(run(asked(&nowhere, &[])).is_err(), "nothing to load");
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let dir = repo.root();
        repository(dir);
        assert_eq!(run(asked(dir, &["--write-baseline"])).unwrap(), 0);
        assert_eq!(run(asked(dir, &["--format", "json"])).unwrap(), 0);
        let baseline = dir.join(BASELINE);
        let text = std::fs::read_to_string(&baseline).unwrap();
        assert!(text.ends_with("\nscripts/x\n"), "{text}");

        std::fs::remove_file(&baseline).unwrap();
        std::fs::create_dir(&baseline).unwrap();
        assert!(
            run(asked(dir, &["--write-baseline"])).is_err(),
            "a directory is no baseline"
        );
        let unread = check(dir);
        assert_eq!(exit_code(&unread), EXIT_UNMEASURED);
        assert!(rendered(&unread).contains(BASELINE));

        std::fs::remove_dir_all(dir.join(".ai")).unwrap();
        std::fs::write(dir.join(".ai"), "a file").unwrap();
        assert!(write(dir).is_err(), "no directory to write it in");
    }

    /// `majordomus stack check` over `root` with `options`, as the command line parses it.
    fn asked(root: &Path, options: &[&str]) -> StackArgs {
        use clap::Parser;
        let share = crate::synthetic::crate_share();
        let base = [
            "majordomus",
            "stack",
            "check",
            "--repo",
            root.to_str().unwrap(),
            "--share",
            share.to_str().unwrap(),
        ];
        let cli = crate::cli::Cli::try_parse_from(base.iter().chain(options)).unwrap();
        let crate::cli::Command::Stack(args) = cli.command else {
            panic!("not the stack command")
        };
        args
    }

    /// A git repository with one script that runs Python and no baseline.
    fn repository(root: &Path) {
        std::fs::create_dir_all(root.join(".ai/repo")).unwrap();
        let ok = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(root)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join("scripts/x"), "python3 -c 1\n").unwrap();
    }
}
