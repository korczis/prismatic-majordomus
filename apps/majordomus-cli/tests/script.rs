//! The `script` module over MCP and the command line, as a client calls it (ADR 0069).
//!
//! A tracked script runs the same through `majordomus_script_run` and `majordomus script
//! run`: the same output and the same capability calls, the write above its grant refused
//! on both. `majordomus_script_list` and `majordomus script list` name the same files with
//! the same digests, and a name no tracked script has is not found on both.

mod common;
use std::io::Write;
use std::process::Stdio;

use common::{run_in, Fixture};
use serde_json::{json, Value};

/// One `tools/call` over the stdio transport, after `initialize`: the tool's result.
fn mcp_call(f: &Fixture, tool: &str, arguments: Value) -> Value {
    let mut child = common::majordomus()
        .arg("mcp")
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .current_dir(f.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } } })).unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let frames: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    frames[1]["result"].clone()
}

/// The command line's JSON answer, and its exit code.
fn cli(f: &Fixture, args: &[&str]) -> (i32, Value) {
    let (code, out, err) = run_in(&f.root(), args, "");
    let value = serde_json::from_str(&out).unwrap_or(Value::Null);
    assert!(code != 0 || !value.is_null(), "{args:?}: {out}\n{err}");
    (code, value)
}

/// What two runs must agree on: the output and each call without its timing.
fn without_timing(answer: &Value) -> Value {
    let calls: Vec<Value> = answer["calls"]
        .as_array()
        .expect("calls")
        .iter()
        .map(|c| json!({ "id": c["id"], "ok": c["ok"], "error": c["error"] }))
        .collect();
    json!({ "output": answer["output"], "calls": calls })
}

const PROBE: &str = "let info = cap(\"repository.info\", #{});
let write = cap(\"plan.transition\", #{});
#{ read: info.ok, refused: !write.ok, seen: input.n }
";

#[test]
fn a_tracked_script_answers_alike_over_mcp_and_the_command_line() {
    let f = Fixture::new();
    f.write(".ai/repo/scripts/probe.rhai", PROBE);
    f.commit("a tracked script");

    let listed = mcp_call(&f, "majordomus_script_list", json!({}));
    assert_ne!(listed["isError"], json!(true), "{listed}");
    let listed = &listed["structuredContent"];
    assert_eq!(listed["scripts"][0]["name"], "probe", "{listed}");
    assert_eq!(listed["scripts"][0]["path"], ".ai/repo/scripts/probe.rhai");
    let (code, by_cli) = cli(&f, &["script", "list", "--format", "json"]);
    assert_eq!(code, 0);
    assert_eq!(&by_cli, listed, "the command line lists what MCP lists");

    let ran = mcp_call(
        &f,
        "majordomus_script_run",
        json!({ "name": "probe", "input": { "n": 7 } }),
    );
    assert_ne!(ran["isError"], json!(true), "{ran}");
    let ran = &ran["structuredContent"];
    assert_eq!(
        ran["output"],
        json!({ "read": true, "refused": true, "seen": 7 }),
        "{ran}"
    );
    assert_eq!(ran["calls"][0]["id"], "repository.info");
    assert_eq!(ran["calls"][1]["id"], "plan.transition");
    assert_eq!(ran["calls"][1]["ok"], false);
    let (code, by_cli) = cli(
        &f,
        &[
            "script",
            "run",
            "probe",
            "--input",
            "{\"n\":7}",
            "--format",
            "json",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(
        without_timing(&by_cli),
        without_timing(ran),
        "the command line runs what MCP runs"
    );

    // a name no tracked script has: an error on both, exit 12 on the command line
    let absent = mcp_call(&f, "majordomus_script_run", json!({ "name": "absent" }));
    assert_eq!(absent["isError"], json!(true), "{absent}");
    let (code, _) = cli(&f, &["script", "run", "absent", "--format", "json"]);
    assert_eq!(code, 12);
}
