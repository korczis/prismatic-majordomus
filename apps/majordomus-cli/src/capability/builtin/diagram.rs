//! The `diagram` module: no relationship in a published document is typed as text.
//!
//! One capability, `diagram.check`, and it is a gate. The judgement lives in
//! [`crate::diagram::drawn`]; the command line, MCP, HTTP and the benchmark are derived from
//! the declaration here.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "diagram").unwrap();
//! assert_eq!(m.capabilities[0].capability.id.as_str(), "diagram.check");
//! ```

use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CliExposure, Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::diagram::drawn::{self, DrawnReport};
use crate::{capability, module};

use super::{get, mcp, Empty};

fn check(ctx: &Context, _: Empty) -> Result<DrawnReport, CapabilityError> {
    Ok(drawn::check(std::path::Path::new(
        &ctx.index.repository.root,
    )))
}

/// The module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "diagram",
        title: "Diagrams are drawn",
        description: "A relationship in a published document is a mermaid block, which a page draws, links and themes, and never box art or arrows typed as text.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "diagram.check",
                title: "Refuse a diagram typed as text",
                description: "Every Markdown fence and every HTML pre or multi-line code block of the published trees (the documents, the site's pages and templates, the decisions, the rules, the handbook, and the Markdown the UI renders from its sources) that draws a relationship in box art or arrows, each with its document, line, language and first line of content. A mermaid block, literal output fenced as what it is (console, bash, json and the like, or an HTML class or data-lang that says so), a file listing with its annotations, and a quoted HTML comment are not drawings. Reads the files git would commit; no build and no network.",
                input: Empty,
                output: DrawnReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_diagram_check"),
                    http: get("/api/v1/diagram/check"),
                    cli: Some(CliExposure { path: vec!["diagram".into(), "check".into()] }),
                },
                tags: ["diagrams", "documentation", "governance"],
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
    fn it_is_declared_once_and_answers_for_a_repository() {
        let m = module();
        let exposure = &m.capabilities[0].capability.exposure;
        assert_eq!(
            exposure.http.as_ref().unwrap().path,
            "/api/v1/diagram/check"
        );
        assert_eq!(exposure.cli.as_ref().unwrap().path, ["diagram", "check"]);
        let repo = SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let answer = ctx
            .execute("diagram.check", serde_json::json!({}))
            .expect("an answer");
        assert!(answer["drawings"].is_array());
    }
}
