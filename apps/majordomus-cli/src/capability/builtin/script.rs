//! The `script` module: the tracked Rhai scripts of ADR 0069 as capabilities of the one
//! registry.
//!
//! `script.run` runs one script under `.ai/repo/scripts/` through the runtime of
//! `crate::script`: the script reaches the repository only by `cap(id, input)`, which calls
//! the capability through the same executor every transport uses, and only those whose
//! effect is `read`. A script under a read grant cannot change anything, so `script.run`
//! is itself a read; it stops at its next operation when its execution is asked to stop.
//! `script.list` names the scripts there are, each with the digest of its file.
//!
//! Both are declared here once; the command line (`majordomus script run`, `majordomus
//! script list`), the HTTP routes, the OpenAPI operations, the MCP tools and the Cockpit's
//! runner are derived from these declarations.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "script").unwrap();
//! let ids: Vec<&str> = m.capabilities.iter().map(|e| e.capability.id.as_str()).collect();
//! assert_eq!(ids, ["script.run", "script.list"]);
//! assert_eq!(m.capabilities[0].capability.exposure.cli.as_ref().unwrap().path, ["script", "run"]);
//! ```

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{
    BenchmarkPolicy, CachePolicy, CliExposure, Exposure, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::script::{self, Grant, ScriptError};
use crate::{capability, module};

use super::{get, mcp, post, Empty};

/// The deadline a run is given when its input names none, in milliseconds.
pub const SCRIPT_DEFAULT_DEADLINE_MS: u64 = 60_000;

/// The longest deadline a run may ask for, in milliseconds: ten minutes.
pub const SCRIPT_MAX_DEADLINE_MS: u64 = 600_000;

/// The input of `script.run`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptRunInput {
    /// The script's name under `.ai/repo/scripts/`, without its `.rhai` extension
    /// (`repository-probe`, `scoring`). Only a file git tracks there runs.
    pub name: String,
    /// What the script sees as its constant `input`; an empty object when absent.
    #[serde(default)]
    pub input: Map<String, Value>,
    /// The wall-clock bound of the run in milliseconds, at most 600000; 60000 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 600_000))]
    pub deadline_ms: Option<u64>,
}

impl BenchmarkCases for ScriptRunInput {
    /// The tracked probe: one read through `cap` and one call above the grant, refused. A
    /// repository that does not track it answers `not_found`, which is not a failure of
    /// the run.
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new(
            "repository-probe",
            ScriptRunInput {
                name: "repository-probe".into(),
                input: Map::new(),
                deadline_ms: None,
            },
        )]
    }
}

/// One capability call a script made, in the order it made them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptCallRecord {
    /// The capability asked for.
    pub id: String,
    /// Whether it answered with an output.
    pub ok: bool,
    /// How long the call took, refusals included.
    pub elapsed_ms: u64,
    /// Why it did not answer, when it did not; null when it did.
    pub error: Option<String>,
}

/// What `script.run` answers: the script's last expression and every call it made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptRunAnswer {
    /// The script's last expression, as JSON.
    pub output: Value,
    /// Every `cap` call, in order, refusals included.
    pub calls: Vec<ScriptCallRecord>,
}

/// One tracked script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptEntry {
    /// The name `script.run` takes: the path under `.ai/repo/scripts/` without `.rhai`.
    pub name: String,
    /// The repository-relative path of the file.
    pub path: String,
    /// `sha256:` and the hexadecimal SHA-256 of the file as it is in the working tree.
    pub digest: String,
}

/// What `script.list` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptListAnswer {
    /// The directory the scripts are read from, repository-relative.
    pub directory: String,
    /// Every tracked `.rhai` file under it, in git's order.
    pub scripts: Vec<ScriptEntry>,
}

/// The error a caller of `script.run` sees: the script's own error, which names the file
/// and, where the engine knows it, the line and column.
fn refusal(e: ScriptError) -> CapabilityError {
    let message = e.to_string();
    match e {
        ScriptError::Refused { .. } => CapabilityError::NotFound(message),
        ScriptError::Compile { .. } | ScriptError::Output { .. } => {
            CapabilityError::Internal(message)
        }
        ScriptError::Runtime { .. }
        | ScriptError::Cancelled { .. }
        | ScriptError::Deadline { .. } => CapabilityError::Refused(message),
    }
}

fn run(ctx: &Context, input: ScriptRunInput) -> Result<ScriptRunAnswer, CapabilityError> {
    let deadline_ms = input.deadline_ms.unwrap_or(SCRIPT_DEFAULT_DEADLINE_MS);
    if deadline_ms == 0 || deadline_ms > SCRIPT_MAX_DEADLINE_MS {
        return Err(CapabilityError::InvalidInput(format!(
            "deadline_ms is {deadline_ms}; it is between 1 and {SCRIPT_MAX_DEADLINE_MS}"
        )));
    }
    let grant = Grant {
        deadline: Duration::from_millis(deadline_ms),
        ..Grant::default()
    };
    let outcome =
        script::run(ctx, &input.name, Value::Object(input.input), &grant).map_err(refusal)?;
    Ok(ScriptRunAnswer {
        output: outcome.output,
        calls: outcome
            .calls
            .into_iter()
            .map(|c| ScriptCallRecord {
                id: c.id,
                ok: c.ok,
                elapsed_ms: c.elapsed_ms,
                error: c.error,
            })
            .collect(),
    })
}

fn list(ctx: &Context, _: Empty) -> Result<ScriptListAnswer, CapabilityError> {
    let root = std::path::Path::new(&ctx.index.repository.root);
    let prefix = format!("{}/", script::source::SCRIPTS);
    let tracked = crate::git::ls_files(root, script::source::SCRIPTS)
        .map_err(|e| CapabilityError::Internal(format!("git ls-files: {e}")))?;
    let mut scripts = Vec::new();
    for path in tracked {
        let Some(name) = path
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".rhai"))
        else {
            continue;
        };
        let bytes = std::fs::read(root.join(&path))
            .map_err(|e| CapabilityError::Internal(format!("{path}: {e}")))?;
        scripts.push(ScriptEntry {
            name: name.to_string(),
            digest: digest(&bytes),
            path,
        });
    }
    Ok(ScriptListAnswer {
        directory: script::source::SCRIPTS.to_string(),
        scripts,
    })
}

fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("sha256:{:x}", Sha256::digest(bytes))
}

/// The module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "script",
        title: "Scripts",
        description: "The tracked Rhai scripts of the layer run as capabilities (ADR 0069): a script under .ai/repo/scripts/ reaches the repository only through capabilities, called by the same executor every transport uses, and only those whose effect its grant admits.",
        stability: Stability::Experimental,
        capabilities: [
            capability! {
                id: "script.run",
                title: "Run a tracked script",
                description: "Run the Rhai script .ai/repo/scripts/<name>.rhai — only a file git tracks — over `input`, and answer its last expression with every capability call it made, in order. The script reaches the repository only through `cap(id, input)`, which calls the capability through the executor; the grant is read-only, so a call to a capability that changes anything is refused and answered `ok: false`, and the run changes nothing. A script does not call a script. The run is bounded by operation, depth and size limits and by `deadline_ms`, and stops at its next operation when its execution is cancelled. An error names the file, line and column: a name that resolves to no tracked script is not_found, a script that throws, runs out of time or is cancelled is refused, and a script that does not compile is internal.",
                input: ScriptRunInput,
                output: ScriptRunAnswer,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_script_run"),
                    http: post("/api/v1/script/run"),
                    cli: Some(CliExposure { path: vec!["script".into(), "run".into()] }),
                },
                tags: ["script", "automation"],
                cache: CachePolicy::Disabled,
                // A script runs only from a file this repository tracks under
                // .ai/repo/scripts/; a benchmark fixture tracks none, so its honest answer
                // there is not_found and timing it would time an error path. The run is
                // proved by this module's tests and tests/script.rs.
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::RepositoryDeclaration },
                handler: run,
            }
            .cancellable(),
            capability! {
                id: "script.list",
                title: "List the tracked scripts",
                description: "Every .rhai file git tracks under .ai/repo/scripts/: the name script.run takes, the repository-relative path and the SHA-256 of the file as it is in the working tree. Reads git's index and the files; nothing runs.",
                input: Empty,
                output: ScriptListAnswer,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_script_list"),
                    http: get("/api/v1/script/list"),
                    cli: Some(CliExposure { path: vec!["script".into(), "list".into()] }),
                },
                tags: ["script", "automation"],
                handler: list,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{CapabilityKind, Effect};
    use crate::synthetic::SyntheticRepository;
    use serde_json::json;
    use std::process::Command;

    fn git(root: &std::path::Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(args)
            .current_dir(root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .status()
            .expect("git runs")
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A synthetic repository whose scripts directory tracks the given files.
    fn with_scripts(files: &[(&str, &str)]) -> (SyntheticRepository, std::sync::Arc<Context>) {
        let repo = SyntheticRepository::small().expect("a repository");
        let root = repo.root().to_path_buf();
        if !root.join(".git").exists() {
            git(&root, &["init", "-q"]);
        }
        for (name, text) in files {
            let path = root.join(script::source::SCRIPTS).join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            git(&root, &["add", "-f", path.to_str().unwrap()]);
        }
        let ctx = repo.context().expect("a context");
        (repo, ctx)
    }

    #[test]
    fn the_declarations_are_reads_and_run_is_cancellable() {
        let m = module();
        assert_eq!(m.id.as_str(), "script");
        let run = &m.capabilities[0].capability;
        assert_eq!(run.kind, CapabilityKind::Query);
        assert_eq!(run.execution.effect, Effect::Read);
        assert!(
            run.execution.cancellable,
            "a script stops when it is asked to"
        );
        assert_eq!(
            run.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()),
            Some("majordomus_script_run")
        );
        assert_eq!(
            run.exposure.http.as_ref().unwrap().path,
            "/api/v1/script/run"
        );
        let list = &m.capabilities[1].capability;
        assert_eq!(list.execution.effect, Effect::Read);
        assert_eq!(list.exposure.cli.as_ref().unwrap().path, ["script", "list"]);
    }

    #[test]
    fn a_tracked_script_runs_through_the_executor_and_records_its_calls() {
        let (_repo, ctx) = with_scripts(&[
            (
                "probe.rhai",
                "let info = cap(\"repository.info\", #{});\nlet write = cap(\"plan.transition\", #{});\n#{ read: info.ok, refused: !write.ok, seen: input.n }\n",
            ),
            ("nested/other.rhai", "1\n"),
            ("notes.txt", "not a script\n"),
        ]);
        let answer = ctx
            .execute(
                "script.run",
                json!({ "name": "probe", "input": { "n": 3 } }),
            )
            .expect("the probe runs");
        assert_eq!(
            answer["output"],
            json!({ "read": true, "refused": true, "seen": 3 })
        );
        let calls = answer["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["id"], "repository.info");
        assert_eq!(calls[0]["ok"], true);
        assert!(calls[0]["error"].is_null());
        assert_eq!(calls[1]["ok"], false);
        assert!(calls[1]["error"]
            .as_str()
            .unwrap()
            .contains("above this script's grant"));

        // the input defaults to an empty object
        let bare = ctx
            .execute("script.run", json!({ "name": "nested/other" }))
            .unwrap();
        assert_eq!(bare["output"], 1);

        let listed = ctx.execute("script.list", json!({})).unwrap();
        assert_eq!(listed["directory"], ".ai/repo/scripts");
        let names: Vec<&str> = listed["scripts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["nested/other", "probe"], "git's order, .rhai only");
        let probe = &listed["scripts"][1];
        assert_eq!(probe["path"], ".ai/repo/scripts/probe.rhai");
        assert_eq!(
            probe["digest"],
            digest(
                std::fs::read(_repo.root().join(".ai/repo/scripts/probe.rhai"))
                    .unwrap()
                    .as_slice()
            )
        );
        assert!(probe["digest"].as_str().unwrap().starts_with("sha256:"));

        // a file git tracks and the working tree no longer has cannot be listed with a digest
        std::fs::remove_file(_repo.root().join(".ai/repo/scripts/probe.rhai")).unwrap();
        let gone = ctx.execute("script.list", json!({})).unwrap_err();
        assert_eq!(gone.code(), "internal", "{gone}");
        assert!(
            gone.to_string().contains(".ai/repo/scripts/probe.rhai"),
            "{gone}"
        );
    }

    #[test]
    fn each_script_error_keeps_its_position_and_maps_to_a_category() {
        let (_repo, ctx) = with_scripts(&[
            ("throws.rhai", "let x = 1;\nthrow \"no\";\n"),
            ("broken.rhai", "let = ;\n"),
            ("spins.rhai", "loop { }\n"),
            ("fnptr.rhai", "Fn(\"abs\")\n"),
        ]);
        let missing = ctx
            .execute("script.run", json!({ "name": "absent" }))
            .unwrap_err();
        assert_eq!(missing.code(), "not_found", "{missing}");
        assert!(missing.to_string().contains("absent"), "{missing}");

        let thrown = ctx
            .execute("script.run", json!({ "name": "throws" }))
            .unwrap_err();
        assert_eq!(thrown.code(), "refused", "{thrown}");
        assert!(
            thrown
                .to_string()
                .contains(".ai/repo/scripts/throws.rhai:2:"),
            "{thrown}"
        );

        let broken = ctx
            .execute("script.run", json!({ "name": "broken" }))
            .unwrap_err();
        assert_eq!(broken.code(), "internal", "{broken}");
        assert!(broken.to_string().contains("broken.rhai:1:"), "{broken}");

        let late = ctx
            .execute("script.run", json!({ "name": "spins", "deadline_ms": 5 }))
            .unwrap_err();
        assert_eq!(late.code(), "refused", "{late}");
        assert!(late.to_string().contains("deadline of 5 ms"), "{late}");

        let output = ctx
            .execute("script.run", json!({ "name": "fnptr" }))
            .unwrap_err();
        assert_eq!(output.code(), "internal", "{output}");

        // cancellation is a refusal that names the file
        let cancelled = refusal(ScriptError::Cancelled {
            at: script::At {
                file: "x.rhai".into(),
                line: Some(1),
                column: Some(2),
            },
        });
        assert_eq!(cancelled.code(), "refused");
        assert!(cancelled.to_string().contains("x.rhai:1:2"), "{cancelled}");
    }

    #[test]
    fn outside_a_git_repository_nothing_is_listed_and_that_is_an_error() {
        let repo = SyntheticRepository::small().expect("a repository");
        assert!(
            !repo.root().join(".git").exists(),
            "the fixture is not a git work tree"
        );
        let ctx = repo.context().expect("a context");
        let e = ctx.execute("script.list", json!({})).unwrap_err();
        assert_eq!(e.code(), "internal", "{e}");
        assert!(e.to_string().contains("git ls-files"), "{e}");
    }

    #[test]
    fn a_deadline_outside_its_bounds_is_invalid_input() {
        let (_repo, ctx) = with_scripts(&[]);
        for bad in [0, SCRIPT_MAX_DEADLINE_MS + 1] {
            let e = run(
                &ctx,
                ScriptRunInput {
                    name: "x".into(),
                    input: Map::new(),
                    deadline_ms: Some(bad),
                },
            )
            .unwrap_err();
            assert_eq!(e.code(), "invalid_input", "{e}");
        }
    }

    #[test]
    fn the_benchmark_case_names_the_tracked_probe() {
        let (_repo, ctx) = with_scripts(&[]);
        let cases = ScriptRunInput::benchmark_cases(&CaseContext::of(&ctx));
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].input.name, "repository-probe");
        // in a repository that does not track it the case is answered, not failed
        let e = ctx
            .execute("script.run", serde_json::to_value(&cases[0].input).unwrap())
            .unwrap_err();
        assert_eq!(e.code(), "not_found");
        // and with nothing tracked the list is empty, not an error
        let listed = ctx.execute("script.list", json!({})).unwrap();
        assert_eq!(listed["scripts"], json!([]));
    }
}
