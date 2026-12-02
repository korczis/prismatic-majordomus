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
    let (words, input) = request(&args.command)?;
    let app = App::load(&args.repo)?;
    let ctx = &app.context;
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let id = ctx
        .registry
        .by_cli(&words)
        .map(|c| c.id.as_str())
        .ok_or_else(|| Error::Protocol {
            reason: format!(
                "no capability is exposed as `majordomus {}`",
                words.join(" ")
            ),
        })?;
    let value = ctx
        .execute(id, input)
        .map_err(crate::commands::executions::map)?;
    let mut buf = Vec::new();
    render(&mut buf, &args.command, args.format, &value)?;
    std::io::stdout()
        .lock()
        .write_all(&buf)
        .map_err(Error::Transport)?;
    Ok(0)
}

/// The capability's CLI words and its input, from the parsed arguments.
fn request(command: &ScriptCommand) -> Result<([&'static str; 2], Value)> {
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
            Ok((["script", "run"], body))
        }
        ScriptCommand::List => Ok((["script", "list"], json!({}))),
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
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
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
        let (words, body) = request(&run_command(Some(r#"{"n":1}"#), Some(5))).unwrap();
        assert_eq!(words, ["script", "run"]);
        assert_eq!(
            body,
            json!({ "name": "probe", "input": { "n": 1 }, "deadline_ms": 5 })
        );
        let (_, bare) = request(&run_command(None, None)).unwrap();
        assert_eq!(bare, json!({ "name": "probe", "input": {} }));
        let (words, list) = request(&ScriptCommand::List).unwrap();
        assert_eq!(words, ["script", "list"]);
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
        let mut buf = Vec::new();
        let e = render(
            &mut buf,
            &ScriptCommand::List,
            OutputFormat::Text,
            &json!({ "x": 1 }),
        )
        .unwrap_err();
        assert!(e.to_string().contains("cannot read"), "{e}");
    }
}
