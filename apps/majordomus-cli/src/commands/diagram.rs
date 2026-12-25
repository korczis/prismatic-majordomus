//! `majordomus diagram check`: no published relationship is typed as text, through the
//! registry's `diagram.check`. The capability judges; this command renders the answer and
//! chooses the exit code from it.

use std::io::Write;

use crate::app::App;
use crate::cli::{DiagramArgs, DiagramCommand, OutputFormat};
use crate::diagram::drawn::DrawnReport;
use crate::error::{Error, Result};

use super::shell::{EXIT_FINDINGS, EXIT_UNMEASURED};

/// Run `majordomus diagram`.
pub fn run(args: DiagramArgs) -> Result<u8> {
    let DiagramCommand::Check = args.command;
    let app = App::load(&args.repo)?;
    let protocol = |reason: String| Error::Protocol { reason };
    let value = app
        .context
        .execute("diagram.check", serde_json::json!({}))
        .map_err(|e| protocol(e.to_string()))?;
    let report: DrawnReport =
        serde_json::from_value(value.clone()).map_err(|e| protocol(e.to_string()))?;
    let (text, code) = render(&report);
    let shown = match args.format {
        OutputFormat::Json => format!("{value:#}\n"),
        OutputFormat::Text => text,
    };
    std::io::stdout()
        .lock()
        .write_all(shown.as_bytes())
        .map_err(Error::Transport)?;
    Ok(code)
}

/// The report as a person reads it, and the exit code it earns.
fn render(report: &DrawnReport) -> (String, u8) {
    if let Some(reason) = &report.reason {
        return (
            format!("diagram check: not measured: {reason}\n"),
            EXIT_UNMEASURED,
        );
    }
    let read = report.documents;
    if report.passes {
        return (
            format!("diagram check: no diagram is typed as text in {read} document(s)\n"),
            0,
        );
    }
    let mut out = String::new();
    for d in &report.drawings {
        out += &format!("FAIL  {}:{}  {}  {}\n", d.path, d.line, d.language, d.first);
    }
    out += &format!(
        "diagram check: {} diagram(s) typed as text in {read} document(s)\n      remedy: {}\n",
        report.drawings.len(),
        report.remedy
    );
    (out, EXIT_FINDINGS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::drawn::find;

    #[test]
    fn the_exit_code_and_the_words_agree() {
        let mut report = DrawnReport {
            measured: true,
            reason: None,
            documents: 2,
            drawings: Vec::new(),
            remedy: "draw it".into(),
            passes: true,
        };
        let (text, code) = render(&report);
        assert_eq!(code, 0);
        assert!(text.contains("no diagram is typed as text in 2"), "{text}");
        report.drawings = find("docs/a.md", "```\na --> b\n```\n");
        report.passes = false;
        let (text, code) = render(&report);
        assert_eq!(code, EXIT_FINDINGS);
        assert!(
            text.starts_with("FAIL  docs/a.md:1  text  a --> b\n"),
            "{text}"
        );
        assert!(text.ends_with("remedy: draw it\n"), "{text}");
        report.reason = Some("no git".into());
        let (text, code) = render(&report);
        assert_eq!(code, EXIT_UNMEASURED);
        assert_eq!(text, "diagram check: not measured: no git\n");
    }
}
