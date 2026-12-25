//! `majordomus stack`: the one-stack gate at the command line. `check` asks the capability
//! `stack.check` through the registry, renders its report and exits 10 on a finding, 12
//! when the tree could not be measured; `--write-baseline` first records today's units in
//! `.ai/repo/python-baseline.txt`, the deliberate act of accepting what the tree carries.

use std::io::Write;

use serde_json::json;

use crate::app::App;
use crate::cli::{OutputFormat, StackArgs, StackCommand};
use crate::error::{Error, Result};
use crate::stack::{baseline_text, enumerate, PythonReport, BASELINE};

/// The exit code when a finding stands.
pub const EXIT_FINDINGS: u8 = 10;
/// The exit code when the tree could not be measured: not a pass.
pub const EXIT_UNMEASURED: u8 = 12;

/// Run `majordomus stack`.
pub fn run(args: StackArgs) -> Result<u8> {
    let StackCommand::Check { write_baseline } = args.command;
    let app = App::load(&args.repo)?;
    let ctx = &app.context;
    if write_baseline {
        write(std::path::Path::new(&ctx.index.repository.root))?;
    }
    let words = ["stack".to_string(), "check".to_string()];
    let id = ctx
        .registry
        .by_cli(&words)
        .map(|c| c.id.as_str())
        .ok_or_else(|| Error::Protocol {
            reason: "no capability is exposed as `majordomus stack check`".into(),
        })?;
    let value = ctx.execute(id, json!({})).map_err(|e| Error::Protocol {
        reason: e.to_string(),
    })?;
    let report: PythonReport =
        serde_json::from_value(value.clone()).map_err(|e| Error::Protocol {
            reason: format!("stack.check answered with something this command cannot read: {e}"),
        })?;

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match args.format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())
        )
        .map_err(Error::Transport)?,
        OutputFormat::Text => render(&mut out, &report)?,
    }
    Ok(exit_code(&report))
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
fn write(root: &std::path::Path) -> Result<()> {
    let (units, _) = enumerate(root).map_err(|reason| Error::Protocol { reason })?;
    let path = root.join(BASELINE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::Transport)?;
    }
    std::fs::write(&path, baseline_text(&units)).map_err(Error::Transport)
}

/// The terminal rendering of one report: every finding with its remedy, then the verdict
/// with the population it is about.
fn render<W: Write>(out: &mut W, report: &PythonReport) -> Result<()> {
    let w = |out: &mut W, s: String| writeln!(out, "{s}").map_err(Error::Transport);
    if !report.measured {
        return w(
            out,
            format!(
                "stack check: not measured: {}",
                report.reason.as_deref().unwrap_or("no reason given")
            ),
        );
    }
    for f in &report.findings {
        let line = f.line.map(|l| format!(":{l}")).unwrap_or_default();
        w(
            out,
            format!("FAIL  {}  {}{line}  {}", f.code, f.path, f.message),
        )?;
        w(out, format!("      remedy: {}", f.remedy))?;
    }
    let files = report.units.iter().filter(|u| u.kind == "file").count();
    let invocations = report.units.len() - files;
    let verdict = if report.passes { "OK" } else { "FAIL" };
    w(
        out,
        format!(
            "{verdict}    stack check: {} Python file(s) and {} invoking file(s) outside the fixture, {} recorded in {}{}, {} fixture file(s) counted apart, {} finding(s)",
            files,
            invocations,
            report.units.iter().filter(|u| u.recorded).count(),
            report.baseline,
            if report.baseline_present { "" } else { " (absent)" },
            report.fixture_files,
            report.findings.len()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_code_follows_the_report() {
        let mut r = crate::stack::check(std::env::temp_dir().as_path());
        r.measured = false;
        assert_eq!(exit_code(&r), EXIT_UNMEASURED);
        r.measured = true;
        r.passes = false;
        assert_eq!(exit_code(&r), EXIT_FINDINGS);
        r.passes = true;
        assert_eq!(exit_code(&r), 0);
    }
}
