//! The `python` module: where the repository still runs Python, against the list that only
//! shrinks.
//!
//! One capability, `python.check`, and it is a gate. The judgement lives in
//! [`crate::automation::python`]; this module declares it once and every projection — the
//! command line, MCP, HTTP, the benchmark — is derived from the declaration.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "python").unwrap();
//! assert_eq!(m.capabilities[0].capability.id.as_str(), "python.check");
//! ```

use crate::automation::python::{self, PythonReport};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CliExposure, Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::{capability, module};

use super::{get, mcp, Empty};

fn check(ctx: &Context, _: Empty) -> Result<PythonReport, CapabilityError> {
    Ok(python::check(std::path::Path::new(
        &ctx.index.repository.root,
    )))
}

/// The module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "python",
        title: "Python that is left",
        description: "Every file that still runs Python, held to a tracked list that only shrinks: new logic is typed Rust, a Rhai script over typed capabilities, or Rust compiled to WebAssembly.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "python.check",
                title: "Refuse new Python",
                description: "Every code file that uses Python — a .py file, or a line outside a comment that names python or python3 — against .ai/repo/automation/python.jsonl: a file that is not listed, one that uses more than its record allows, a record that allows more than the file uses, a record whose file uses none, one that does not say why it is Python and what replaces it, a duplicate and one out of order are each a finding with its remedy. Reads the files git would commit; no build and no network.",
                input: Empty,
                output: PythonReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_python_check"),
                    http: get("/api/v1/python/check"),
                    cli: Some(CliExposure { path: vec!["python".into(), "check".into()] }),
                },
                tags: ["python", "governance", "migration"],
                handler: check,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        let exposure = &m.capabilities[0].capability.exposure;
        assert_eq!(
            exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()),
            Some("majordomus_python_check")
        );
        assert_eq!(exposure.http.as_ref().unwrap().path, "/api/v1/python/check");
        assert_eq!(exposure.cli.as_ref().unwrap().path, ["python", "check"]);
    }

    #[test]
    fn it_answers_for_a_repository() {
        let repo = SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let answer = ctx
            .execute("python.check", serde_json::json!({}))
            .expect("an answer");
        assert_eq!(answer["baseline"], python::BASELINE);
    }
}
