//! `majordomus python check`: where the repository still runs Python, through the registry's
//! `python.check`. The capability judges; this command renders the answer and chooses the exit
//! code from it.

use std::io::Write;

use crate::app::App;
use crate::automation::python::PythonReport;
use crate::cli::{OutputFormat, PythonArgs, PythonCommand};
use crate::error::{Error, Result};

use super::shell::{EXIT_FINDINGS, EXIT_UNMEASURED};

/// Run `majordomus python`.
pub fn run(args: PythonArgs) -> Result<u8> {
    let PythonCommand::Check = args.command;
    let app = App::load(&args.repo)?;
    let protocol = |reason: String| Error::Protocol { reason };
    let value = app
        .context
        .execute("python.check", serde_json::json!({}))
        .map_err(|e| protocol(e.to_string()))?;
    let report: PythonReport =
        serde_json::from_value(value.clone()).map_err(|e| protocol(e.to_string()))?;
    let shown = match args.format {
        OutputFormat::Json => format!("{value:#}\n"),
        OutputFormat::Text => render(&report),
    };
    std::io::stdout()
        .lock()
        .write_all(shown.as_bytes())
        .map_err(Error::Transport)?;
    Ok(exit_code(&report))
}

/// The exit code a report earns; a tree that could not be read is not a pass.
fn exit_code(report: &PythonReport) -> u8 {
    match (report.measured, report.passes) {
        (false, _) => EXIT_UNMEASURED,
        (true, true) => 0,
        (true, false) => EXIT_FINDINGS,
    }
}

/// Every finding with its remedy, then the verdict with the population it is about.
fn render(report: &PythonReport) -> String {
    if let Some(reason) = report.reason.as_deref().filter(|_| !report.measured) {
        return format!("python check: not measured: {reason}\n");
    }
    let mut out = String::new();
    for f in &report.findings {
        out += &format!(
            "FAIL  {}  {}\n      remedy: {}\n",
            f.code, f.message, f.remedy
        );
    }
    let verdict = match report.findings.len() {
        0 => "clean".to_string(),
        n => format!("{n} finding(s)"),
    };
    out.push_str(&format!(
        "python check: {verdict}; {} use(s), {} file(s) listed in {}\n",
        report.uses,
        report.units.len(),
        report.baseline
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::python::PythonFinding;

    fn report(findings: Vec<PythonFinding>, reason: Option<&str>) -> PythonReport {
        PythonReport {
            measured: reason.is_none(),
            reason: reason.map(String::from),
            baseline: "list".into(),
            uses: 4,
            units: Vec::new(),
            passes: reason.is_none() && findings.is_empty(),
            findings,
        }
    }

    #[test]
    fn the_exit_code_and_the_words_agree() {
        let clean = report(Vec::new(), None);
        assert_eq!(exit_code(&clean), 0);
        assert_eq!(
            render(&clean),
            "python check: clean; 4 use(s), 0 file(s) listed in list\n"
        );
        let finding = PythonFinding {
            path: "scripts/a".into(),
            code: "python.new".into(),
            message: "scripts/a uses Python".into(),
            remedy: "write Rust".into(),
        };
        let refused = report(vec![finding], None);
        assert_eq!(exit_code(&refused), EXIT_FINDINGS);
        assert!(render(&refused).starts_with(
            "FAIL  python.new  scripts/a uses Python\n      remedy: write Rust\npython check: 1"
        ));
        let unread = report(Vec::new(), Some("no git"));
        assert_eq!(exit_code(&unread), EXIT_UNMEASURED);
        assert_eq!(render(&unread), "python check: not measured: no git\n");
    }
}
