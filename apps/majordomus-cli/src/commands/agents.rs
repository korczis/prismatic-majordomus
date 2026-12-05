//! `majordomus agents check`: the Claude Code agent roster and every reference outside it,
//! through the registry's `agents.check` (I5087).
//!
//! The command renders the capability's answer and chooses the exit code from it; the
//! judgement is the capability's, so the terminal, `--format json` and MCP cannot disagree.

use std::io::Write;

use serde_json::json;

use crate::agents::AgentReport;
use crate::app::App;
use crate::cli::{AgentsArgs, AgentsCommand, OutputFormat};
use crate::error::{Error, Result};

/// The exit code when a finding stands.
pub const EXIT_FINDINGS: u8 = 10;

/// The capability the command renders.
const CAPABILITY: &str = "agents.check";

/// Run `majordomus agents`.
pub fn run(args: AgentsArgs) -> Result<u8> {
    run_to(args, &mut std::io::stdout().lock())
}

/// Run `majordomus agents`, printing to `out`.
fn run_to(args: AgentsArgs, out: &mut dyn Write) -> Result<u8> {
    let AgentsCommand::Check { home } = args.command;
    let input = match home {
        Some(home) => json!({ "home": home.display().to_string() }),
        None => json!({}),
    };
    let app = App::load(&args.repo)?;
    let (value, report) = app
        .context
        .execute(CAPABILITY, input)
        .map_err(|e| e.to_string())
        .and_then(read)
        .map_err(|reason| Error::Protocol { reason })?;
    match args.format {
        OutputFormat::Json => writeln!(out, "{value:#}").map_err(Error::Transport)?,
        OutputFormat::Text => render(out, &report).map_err(Error::Transport)?,
    }
    Ok(exit_code(&report))
}

/// The capability's answer as the report it renders, kept beside the answer itself.
fn read(value: serde_json::Value) -> std::result::Result<(serde_json::Value, AgentReport), String> {
    serde_json::from_value(value.clone())
        .map(|report| (value, report))
        .map_err(|e| format!("{CAPABILITY} answered with something this command cannot read: {e}"))
}

/// The exit code a report earns.
fn exit_code(report: &AgentReport) -> u8 {
    if report.passes {
        0
    } else {
        EXIT_FINDINGS
    }
}

/// The roster on one line per source, one line per disabled plugin and per finding, then
/// the verdict.
fn render(out: &mut dyn Write, report: &AgentReport) -> std::io::Result<()> {
    let mut by_source: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
    for agent in &report.roster {
        let source = serde_json::to_value(agent.source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        by_source
            .entry(source)
            .or_default()
            .push(agent.name.as_str());
    }
    for (source, names) in &by_source {
        writeln!(out, "roster {source}: {}", names.join(", "))?;
    }
    for plugin in &report.disabled {
        writeln!(
            out,
            "disabled {}: {}",
            plugin.plugin,
            plugin.agents.join(", ")
        )?;
    }
    for f in &report.findings {
        let at = match f.line {
            Some(line) => format!("{}:{line}", f.path),
            None => f.path.clone(),
        };
        writeln!(
            out,
            "FAIL {} {at} `{}`: {}; {}",
            f.code.as_str(),
            f.subject,
            f.reason,
            f.remedy
        )?;
    }
    writeln!(
        out,
        "agents check: {} agent type(s) in the roster, {} file(s) scanned, {} finding(s){}",
        report.roster.len(),
        report.scanned,
        report.findings.len(),
        if report.home_read {
            ""
        } else {
            " (no home directory read)"
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{DiscoveryMode, RepoArgs};
    use crate::synthetic::{crate_share, SyntheticRepository};

    fn args(
        repo: &SyntheticRepository,
        home: &std::path::Path,
        format: OutputFormat,
    ) -> AgentsArgs {
        AgentsArgs {
            repo: RepoArgs {
                repo: Some(repo.root().to_path_buf()),
                discovery: DiscoveryMode::Filesystem,
                strict: false,
                share: Some(crate_share()),
            },
            command: AgentsCommand::Check {
                home: Some(home.to_path_buf()),
            },
            format,
        }
    }

    /// The regression, end to end through the command: a disabled plugin's agent named by
    /// a command is printed with its reason, the disabled plugin is listed, and the exit
    /// code is 10.
    #[test]
    fn a_finding_is_printed_and_exits_ten() {
        let repo = SyntheticRepository::small().unwrap();
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join(".claude");
        let plugin = claude.join("plugins/cache/official/feature-dev/1.0.1");
        std::fs::create_dir_all(plugin.join("agents")).unwrap();
        std::fs::write(
            plugin.join("agents/code-reviewer.md"),
            "---\nname: code-reviewer\ndescription: Reviews.\n---\n",
        )
        .unwrap();
        std::fs::write(
            claude.join("plugins/installed_plugins.json"),
            format!(
                "{{\"plugins\":{{\"feature-dev@official\":[{{\"installPath\":{:?}}}]}}}}",
                plugin.display().to_string()
            ),
        )
        .unwrap();
        std::fs::create_dir_all(claude.join("commands")).unwrap();
        std::fs::write(
            claude.join("commands/orchestrate.md"),
            "| Review | `feature-dev:code-reviewer` |\n",
        )
        .unwrap();
        std::fs::create_dir_all(claude.join("agents")).unwrap();
        std::fs::write(claude.join("agents/sig-nihl.md"), "# Sig Nihl\n").unwrap();

        let mut out = Vec::new();
        let code = run_to(args(&repo, home.path(), OutputFormat::Text), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, EXIT_FINDINGS, "{text}");
        assert!(text.contains("roster builtin: "), "{text}");
        assert!(
            text.contains("disabled feature-dev@official: feature-dev:code-reviewer"),
            "{text}"
        );
        assert!(
            text.contains(
                "FAIL agents.unknown_reference ~/.claude/commands/orchestrate.md:1 `feature-dev:code-reviewer`"
            ),
            "{text}"
        );
        assert!(
            text.contains("FAIL agents.no_front_matter ~/.claude/agents/sig-nihl.md `sig-nihl`"),
            "{text}"
        );
        assert!(text.contains("2 finding(s)"), "{text}");

        let mut json_out = Vec::new();
        let code = run_to(args(&repo, home.path(), OutputFormat::Json), &mut json_out).unwrap();
        assert_eq!(code, EXIT_FINDINGS);
        let value: serde_json::Value = serde_json::from_slice(&json_out).unwrap();
        // findings are in path order: the agent file sorts before the command
        assert_eq!(value["findings"][0]["code"], "agents.no_front_matter");
        assert_eq!(value["findings"][1]["code"], "agents.unknown_reference");
    }

    /// A clean home passes with exit 0, and a report without a home says so.
    #[test]
    fn a_clean_home_passes() {
        let repo = SyntheticRepository::small().unwrap();
        let home = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        let code = run_to(args(&repo, home.path(), OutputFormat::Text), &mut out).unwrap();
        assert_eq!(code, 0);
        assert!(String::from_utf8(out).unwrap().contains("0 finding(s)"));

        let mut report = crate::agents::check(None, repo.root());
        let mut text = Vec::new();
        render(&mut text, &report).unwrap();
        assert!(String::from_utf8(text)
            .unwrap()
            .contains("(no home directory read)"));
        report.passes = false;
        assert_eq!(exit_code(&report), EXIT_FINDINGS);
    }

    /// An answer that is not a report is a protocol error naming the capability.
    #[test]
    fn an_unreadable_answer_names_the_capability() {
        let err = read(json!({"schema": 1})).unwrap_err();
        assert!(err.contains("agents.check answered"), "{err}");
    }
}
