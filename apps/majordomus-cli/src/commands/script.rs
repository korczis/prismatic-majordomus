//! `majordomus script run` and `majordomus script list`: the tracked scripts, through the
//! registry's `script.run` and `script.list`.
//!
//! The command parses its arguments into the capability's input, calls it through
//! [`crate::capability::Context::execute`] and renders the answer; running, refusing and
//! listing are the capability's, so the terminal, `--format json`, MCP and HTTP answer
//! alike. A name no tracked script has exits 12, as any other missing thing does.

use std::io::Write;

use serde_json::{json, Map, Value};

use crate::app::App;
use crate::capability::builtin::{ScriptListAnswer, ScriptRunAnswer};
use crate::cli::{OutputFormat, ScriptArgs, ScriptCommand};
use crate::error::{Error, Result};

/// Run `majordomus script`.
pub fn run(args: ScriptArgs) -> Result<u8> {
    let (id, input) = request(&args.command)?;
    let app = App::load(&args.repo)?;
    let value = app
        .context
        .execute(id, input)
        .map_err(crate::commands::executions::map)?;
    render(
        &mut std::io::stdout().lock(),
        &args.command,
        args.format,
        &value,
    )
    .map(|()| 0)
}

/// The capability the subcommand projects, and its input, from the parsed arguments. The
/// ids are the ones whose declarations claim `script run` and `script list`; a test holds
/// the two together.
fn request(command: &ScriptCommand) -> Result<(&'static str, Value)> {
    match command {
        ScriptCommand::Run {
            name,
            input,
            deadline_ms,
        } => {
            let input = match input.as_deref() {
                None => Map::new(),
                Some(text) => match serde_json::from_str::<Value>(text) {
                    Ok(Value::Object(map)) => map,
                    Ok(_) => return Err(usage("--input is one JSON object".into())),
                    Err(e) => return Err(usage(format!("--input is not JSON: {e}"))),
                },
            };
            let mut body = json!({ "name": name, "input": input });
            if let Some(ms) = deadline_ms {
                body["deadline_ms"] = json!(ms);
            }
            Ok(("script.run", body))
        }
        ScriptCommand::List => Ok(("script.list", json!({}))),
    }
}

fn usage(reason: String) -> Error {
    Error::Refused {
        code: crate::cli::EXIT_USAGE,
        reason,
    }
}

/// The answer, as JSON or as lines for a person.
fn render<W: Write>(
    out: &mut W,
    command: &ScriptCommand,
    format: OutputFormat,
    value: &Value,
) -> Result<()> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let w = |out: &mut W, s: String| writeln!(out, "{s}").map_err(Error::Transport);
    if matches!(format, OutputFormat::Json) {
        return w(out, pretty(value));
    }
    let unreadable = |e: serde_json::Error| Error::Protocol {
        reason: format!(
            "the script capability answered with something this command cannot read: {e}"
        ),
    };
    match command {
        ScriptCommand::Run { .. } => {
            let answer: ScriptRunAnswer =
                serde_json::from_value(value.clone()).map_err(unreadable)?;
            for c in &answer.calls {
                let verdict = if c.ok { "ok" } else { "refused" };
                let why = c
                    .error
                    .as_deref()
                    .map(|e| format!("  {e}"))
                    .unwrap_or_default();
                w(
                    out,
                    format!("cap {}  {verdict}  {} ms{why}", c.id, c.elapsed_ms),
                )?;
            }
            w(out, pretty(&answer.output))
        }
        ScriptCommand::List => {
            let answer: ScriptListAnswer =
                serde_json::from_value(value.clone()).map_err(unreadable)?;
            if answer.scripts.is_empty() {
                return w(out, format!("no tracked script under {}", answer.directory));
            }
            for s in &answer.scripts {
                w(out, format!("{}  {}  {}", s.name, s.path, s.digest))?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_command(input: Option<&str>, deadline_ms: Option<u64>) -> ScriptCommand {
        ScriptCommand::Run {
            name: "probe".into(),
            input: input.map(str::to_string),
            deadline_ms,
        }
    }

    fn text(command: &ScriptCommand, format: OutputFormat, value: &Value) -> String {
        let mut buf = Vec::new();
        render(&mut buf, command, format, value).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn the_arguments_become_the_capabilitys_input() {
        let (id, body) = request(&run_command(Some(r#"{"n":1}"#), Some(5))).unwrap();
        assert_eq!(id, "script.run");
        assert_eq!(
            body,
            json!({ "name": "probe", "input": { "n": 1 }, "deadline_ms": 5 })
        );
        let (_, bare) = request(&run_command(None, None)).unwrap();
        assert_eq!(bare, json!({ "name": "probe", "input": {} }));
        let (id, list) = request(&ScriptCommand::List).unwrap();
        assert_eq!(id, "script.list");
        assert_eq!(list, json!({}));
        for bad in ["[1]", "{"] {
            let e = request(&run_command(Some(bad), None)).unwrap_err();
            assert_eq!(e.exit_code(), crate::cli::EXIT_USAGE, "{bad}: {e}");
        }
    }

    #[test]
    fn the_rendering_shows_every_call_then_the_output() {
        let answer = json!({
            "output": { "read": true },
            "calls": [
                { "id": "repository.info", "ok": true, "elapsed_ms": 1, "error": null },
                { "id": "plan.transition", "ok": false, "elapsed_ms": 0, "error": "refused: above" },
            ],
        });
        let t = text(&run_command(None, None), OutputFormat::Text, &answer);
        assert!(t.starts_with("cap repository.info  ok  1 ms\n"), "{t}");
        assert!(
            t.contains("cap plan.transition  refused  0 ms  refused: above\n"),
            "{t}"
        );
        assert!(t.contains("\"read\": true"), "{t}");
        let j = text(&run_command(None, None), OutputFormat::Json, &answer);
        assert_eq!(serde_json::from_str::<Value>(&j).unwrap(), answer);

        let none = json!({ "directory": ".ai/repo/scripts", "scripts": [] });
        assert_eq!(
            text(&ScriptCommand::List, OutputFormat::Text, &none),
            "no tracked script under .ai/repo/scripts\n"
        );
        let some = json!({ "directory": ".ai/repo/scripts", "scripts": [
            { "name": "probe", "path": ".ai/repo/scripts/probe.rhai", "digest": "sha256:ab" },
        ]});
        assert_eq!(
            text(&ScriptCommand::List, OutputFormat::Text, &some),
            "probe  .ai/repo/scripts/probe.rhai  sha256:ab\n"
        );
        for command in [run_command(None, None), ScriptCommand::List] {
            let mut buf = Vec::new();
            let e = render(&mut buf, &command, OutputFormat::Text, &json!({ "x": 1 })).unwrap_err();
            assert!(e.to_string().contains("cannot read"), "{e}");
        }
        // a terminal that cannot be written is an error of the command, not a success
        assert!(render(
            &mut Closed,
            &run_command(None, None),
            OutputFormat::Text,
            &answer
        )
        .is_err());
        assert!(render(&mut Closed, &ScriptCommand::List, OutputFormat::Text, &some).is_err());
    }

    /// A writer whose every write fails.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("closed"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn git(root: &std::path::Path, args: &[&str]) {
        assert!(std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .status()
            .expect("git runs")
            .success());
    }

    fn args(root: &std::path::Path, command: ScriptCommand, format: OutputFormat) -> ScriptArgs {
        ScriptArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(root.to_path_buf()),
                discovery: crate::cli::DiscoveryMode::Vcs,
                strict: false,
                share: Some(crate::synthetic::crate_share()),
            },
            command,
            format,
        }
    }

    /// The ids `request` names are the ones the registry projects onto these words.
    #[test]
    fn the_ids_are_the_capabilities_the_words_project() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        for (words, command) in [
            (["script", "run"], run_command(None, None)),
            (["script", "list"], ScriptCommand::List),
        ] {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let projected = ctx.registry.by_cli(&words).map(|c| c.id.as_str());
            assert_eq!(projected, Some(request(&command).unwrap().0), "{words:?}");
        }
    }

    #[test]
    fn the_command_runs_and_lists_through_the_registry_and_maps_its_failures() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let root = repo.root().to_path_buf();
        git(&root, &["init", "-q"]);
        let script = root.join(".ai/repo/scripts/probe.rhai");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#{ seen: input.n }\n").unwrap();
        git(&root, &["add", "-f", script.to_str().unwrap()]);

        let ran = |input: Option<&str>, format| {
            run(args(
                &root,
                ScriptCommand::Run {
                    name: "probe".into(),
                    input: input.map(str::to_string),
                    deadline_ms: None,
                },
                format,
            ))
        };
        assert_eq!(ran(Some(r#"{"n":1}"#), OutputFormat::Json).unwrap(), 0);
        assert_eq!(ran(Some(r#"{"n":1}"#), OutputFormat::Text).unwrap(), 0);
        assert_eq!(
            run(args(&root, ScriptCommand::List, OutputFormat::Text)).unwrap(),
            0
        );
        // a bad --input is refused before the repository is read
        assert_eq!(
            ran(Some("[1]"), OutputFormat::Json)
                .unwrap_err()
                .exit_code(),
            crate::cli::EXIT_USAGE
        );
        // a name no tracked script has is the missing-thing exit code
        let absent = run(args(
            &root,
            ScriptCommand::Run {
                name: "absent".into(),
                input: None,
                deadline_ms: None,
            },
            OutputFormat::Json,
        ))
        .unwrap_err();
        assert_eq!(absent.exit_code(), 12, "{absent}");
        // the parsed command line reaches this command through the one dispatcher
        let share = crate::synthetic::crate_share();
        let cli = <crate::cli::Cli as clap::Parser>::try_parse_from([
            "majordomus",
            "script",
            "list",
            "--repo",
            root.to_str().unwrap(),
            "--share",
            share.to_str().unwrap(),
            "--format",
            "json",
        ])
        .unwrap();
        assert_eq!(crate::commands::run(cli).unwrap(), 0);
        // and a directory that is no repository is an error, not an empty answer
        let empty = tempfile::tempdir().unwrap();
        let mut nowhere = args(empty.path(), ScriptCommand::List, OutputFormat::Json);
        nowhere.repo.discovery = crate::cli::DiscoveryMode::Filesystem;
        assert!(run(nowhere).is_err());
    }
}
