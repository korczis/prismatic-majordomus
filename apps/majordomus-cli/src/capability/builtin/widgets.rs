//! The `widgets` module: the declared views of other capabilities, listed and read (I5326).
//! What a widget is, and why these two capabilities are all there is, is [`crate::widgets`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::widgets::{WidgetList, WidgetView};
use crate::{capability, module};

use super::{get, mcp, Empty};

/// The widget a caller that names none is answered: the one about the work itself.
const DEFAULT: &str = "intent.control";

/// The input of `widgets.read`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WidgetReadInput {
    /// The widget's id, as `widgets.list` names it. Absent: `intent.control`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<String>,
    /// What to narrow it to: the id of one of the `choices` it answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Whether the answer also carries the widget drawn as HTML, which is what a host that
    /// shows it asks for. Absent: no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draw: bool,
}

impl BenchmarkCases for WidgetReadInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("default", WidgetReadInput::default()),
            NamedCase::new(
                "drawn",
                WidgetReadInput {
                    draw: true,
                    ..WidgetReadInput::default()
                },
            ),
        ]
    }
}

fn widgets_list(ctx: &Context, _: Empty) -> Result<WidgetList, CapabilityError> {
    crate::widgets::list(ctx)
}

fn widgets_read(ctx: &Context, input: WidgetReadInput) -> Result<WidgetView, CapabilityError> {
    let id = input.widget.as_deref().unwrap_or(DEFAULT);
    crate::widgets::read(ctx, id, input.subject.as_deref(), input.draw)
}

/// The module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "widgets",
        title: "Widgets",
        description: "Declared live views of other capabilities, drawn once, for the UI and for every MCP Apps host.",
        stability: Stability::Experimental,
        capabilities: [
            capability! {
                id: "widgets.list",
                title: "Every widget there is",
                description: "Every widget the distribution declares, discovered from its files: what it answers, the capabilities it reads and offers, where the UI shows it and the MCP Apps resource that draws it; and every declaration that could not be read, with the reason.",
                input: Empty,
                output: WidgetList,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: mcp("majordomus_widgets"), http: get("/api/v1/widgets"), cli: None },
                tags: ["widgets", "introspection"],
                handler: widgets_list,
            },
            capability! {
                id: crate::widgets::READ,
                title: "Show one widget",
                description: "Show one live widget: `intent.control` (an intent, its criteria, milestones and observations), `mesh.status` (machines, runtimes and workers) or any other `widgets.list` names. An MCP Apps host draws it as an interactive view; any other client reads the same view as data and as text. Its actions are other capabilities, called by their own names.",
                input: WidgetReadInput,
                output: WidgetView,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: mcp("majordomus_widget"), http: get("/api/v1/widgets/read"), cli: None },
                tags: ["widgets"],
                handler: widgets_read,
            }
            // it composes reads that answer this machine only (the mesh's records), so it
            // answers this machine only: composing one must not be a way around its limit
            .reads_only_locally(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{Shape, SyntheticRepository};
    use serde_json::json;

    #[test]
    fn a_caller_that_names_no_widget_is_answered_the_one_about_the_work() {
        let repo = SyntheticRepository::new(Shape::default()).expect("a synthetic repository");
        let ctx = repo.context().expect("a context");
        let read = |input| ctx.execute(crate::widgets::READ, input);
        let unasked = read(json!({})).expect("an answer");
        assert_eq!(unasked["widget"]["id"], DEFAULT);
        assert_eq!(unasked, read(json!({ "widget": DEFAULT })).unwrap());
        let listed = ctx.execute("widgets.list", json!({})).expect("a list");
        let ids = listed["widgets"].as_array().expect("widgets");
        assert!(ids.iter().any(|w| w["id"] == DEFAULT));
        assert_eq!(
            read(json!({ "colour": "red" })).unwrap_err().code(),
            "invalid_input"
        );
    }
}
