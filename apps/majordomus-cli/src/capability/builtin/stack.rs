//! The `stack` module: the repository's one stack against the Python it still carries.
//!
//! One capability, `stack.check`, and it is a gate: every `.py` file outside the declared
//! fixture and every governed file that invokes Python must be recorded in
//! `.ai/repo/python-baseline.txt`, and the baseline only shrinks. The judgement lives in
//! [`crate::stack`]; this module declares it once and every projection — the command line,
//! MCP, HTTP — is derived from the declaration.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "stack").unwrap();
//! let c = &m.capabilities[0].capability;
//! assert_eq!(c.id.as_str(), "stack.check");
//! assert_eq!(c.exposure.cli.as_ref().unwrap().path, ["stack", "check"]);
//! ```

use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CliExposure, Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::stack::{self, PythonReport};
use crate::{capability, module};

use super::{get, mcp, Empty};

fn check(ctx: &Context, _: Empty) -> Result<PythonReport, CapabilityError> {
    Ok(stack::check(std::path::Path::new(
        &ctx.index.repository.root,
    )))
}

/// The module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "stack",
        title: "One stack",
        description: "The repository's one stack — Rust, Rhai and WASM — measured against the Python it still carries: a baseline of the files that carry it today, which only shrinks (the intent one-stack-no-python-full-coverage, the owner's order of 2026-12-25).",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "stack.check",
                title: "Refuse new Python",
                description: "Every .py file outside test/fixtures/economics, and every file under bin/, lib/, scripts/, share/, .githooks/, .github/, .claude/hooks/, test/cases/, handbook/, the justfile and .just/ that invokes python or python3 — as git would commit the tree — must be recorded in .ai/repo/python-baseline.txt, and every record there must still carry Python: a new unit is refused (python.new), a record whose file lost its Python is refused until the line goes (python.stale), so the set only shrinks and every removal is a deliberate act the diff shows. The fixture is counted, never refused. Reads the work tree and git; writes nothing.",
                input: Empty,
                output: PythonReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_stack_check"),
                    http: get("/api/v1/stack/check"),
                    cli: Some(CliExposure { path: vec!["stack".into(), "check".into()] }),
                },
                tags: ["stack", "governance", "migration"],
                handler: check,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declaration is the only place these names exist; a refactor that dropped an
    /// exposure would still compile, and this is the assertion that would not.
    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        assert_eq!(m.id.as_str(), "stack");
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(ids, ["stack.check"]);
        let exposure = &m.capabilities[0].capability.exposure;
        assert_eq!(
            exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()),
            Some("majordomus_stack_check")
        );
        assert_eq!(exposure.http.as_ref().unwrap().path, "/api/v1/stack/check");
        assert_eq!(exposure.cli.as_ref().unwrap().path, ["stack", "check"]);
    }
}
