//! The Implement action of an issue, a milestone and an intent inspector (I4880).
//!
//! One panel, adapted from Flowbite Pro's call-to-action card and its confirmation popup on
//! the kit's `--mj-*` classes (ADR 0230; no Pro source is copied): a heading, what the action
//! does, one primary button, and the place where the server's preview is shown with its two
//! answers, confirm and cancel. Nothing on it decides anything. The button asks
//! `devtask.start` for a preview, which names the issues it would start, each under its key,
//! every issue it leaves with why, and a confirmation the server issued; confirming sends that
//! confirmation back, and only then does anything start, one execution per issue
//! (`share/cockpit/moves.js`, `installImplement`). There is no browser dialog: the question is
//! the server's.
//!
//! The capability and its route come from `capabilities.describe`, so this page names no
//! path. The button is rendered disabled and the script enables it, so a page whose script
//! did not load, or a published snapshot no server stands behind, offers nothing it cannot
//! do, and the same request is printed for a terminal beside it. A start writes the
//! repository: the router refuses it from another machine or another origin (ADR 0126), and
//! the panel says so rather than pretending otherwise.

use serde_json::{json, Value};

use crate::capability::Context;
use crate::cockpit::html::{el, El};

use super::view::{nothing, panel};

/// The capability the action asks.
pub const CAPABILITY: &str = "devtask.start";

/// The Implement panel for `kind` (`issue`, `milestone` or `intent`) and `id`.
pub fn action(ctx: &Context, kind: &str, id: &str) -> El {
    let described = ctx
        .execute("capabilities.describe", json!({ "id": CAPABILITY }))
        .ok();
    let at = |pointer: &str| {
        described
            .as_ref()
            .and_then(|d| d.pointer(pointer))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let sub = "Ask this server what would start, read its preview, and confirm it: one execution per issue, however often it is clicked.";
    let (Some(capability), Some(start)) = (at("/id"), at("/exposure/http/path")) else {
        return panel(
            "Implement",
            sub,
            nothing(&format!(
                "This executable has no {CAPABILITY} it serves over HTTP, so nothing can be implemented from this page."
            )),
            &[],
        );
    };
    let effect = at("/execution/effect").unwrap_or_else(|| "repository_mutation".into());
    let what = match kind {
        "issue" => format!("issue {id}"),
        "milestone" => format!("the issues milestone {id} admits now"),
        _ => format!("the issues intent {id} admits now"),
    };
    let request = format!(r#"{{"kind":"{kind}","id":"{id}"}}"#);
    let body = el("div")
        .class("mj-ui-detail")
        .attr("id", "implement")
        .attr("data-mj-implement", kind)
        .attr("data-mj-implement-id", id)
        .attr("data-mj-implement-start", start.clone())
        .attr("data-mj-implement-capability", capability.clone())
        .attr("aria-busy", "false")
        .child(
            el("div")
                .class("mj-ui-detail-head")
                .child(
                    el("p")
                        .class("mj-ui-mono mj-ui-dim")
                        .text(format!("{capability} · {}", effect.replace('_', " "))),
                )
                .child(el("h3").class("mj-ui-detail-title").text(format!("Implement {id}"))),
        )
        .child(el("p").class("mj-ui-lead").text(format!(
            "Implements {what}: the server answers a preview naming each issue, the key it starts under and every issue it leaves, with a confirmation it issued. Only that confirmation starts anything, and a second click or a second tab is answered the same executions."
        )))
        .child(
            el("p")
                .class("mj-alert mj-alert--warn")
                .text("A start writes the repository: this server admits it only from this machine, under its own address."),
        )
        .child(
            el("div").class("mj-ui-badges").child(
                el("button")
                    .class("mj-btn mj-btn--accent")
                    .attr("type", "button")
                    .attr("data-mj-implement-ask", "")
                    // enabled by moves.js: a page whose script did not load offers nothing
                    .flag("disabled")
                    .text("Implement"),
            ),
        )
        .child(
            el("div")
                .attr("data-mj-implement-preview", "")
                .attr("aria-live", "polite"),
        )
        .child(
            el("details")
                .class("mj-details")
                .child(el("summary").class("mj-summary").text("The same from a terminal"))
                .child(el("pre").class("mj-pre").text(format!(
                    "curl -sS -X POST -H 'Content-Type: application/json' -d '{request}' http://127.0.0.1:<port>{start}\n# then the same body with \"confirmation\": the preview's confirmation.token"
                ))),
        );
    panel("Implement", sub, body, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_action_names_its_capability_route_and_work_and_starts_disabled() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let html = action(&ctx, "issue", "I0001").render();
        assert!(html.contains(r#"data-mj-implement="issue""#), "{html}");
        assert!(html.contains(r#"data-mj-implement-id="I0001""#), "{html}");
        assert!(
            html.contains(r#"data-mj-implement-start="/api/v1/devtask/start""#),
            "{html}"
        );
        assert!(
            html.contains(r#"data-mj-implement-capability="devtask.start""#),
            "{html}"
        );
        assert!(html.contains("repository mutation"), "{html}");
        assert!(html.contains("disabled"), "the script enables it: {html}");
        assert!(!html.contains("confirm("), "no browser dialog: {html}");
        let milestone = action(&ctx, "milestone", "m-first").render();
        assert!(
            milestone.contains("milestone m-first admits now"),
            "{milestone}"
        );
        let intent = action(&ctx, "intent", "x").render();
        assert!(intent.contains("intent x admits now"), "{intent}");
    }

    #[test]
    fn without_the_capability_the_panel_says_so_and_offers_nothing() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let index = repo.index().unwrap();
        let modules = crate::capability::builtin::modules()
            .into_iter()
            .map(|mut m| {
                m.capabilities
                    .retain(|e| e.capability.id.as_str() != CAPABILITY);
                m
            })
            .collect();
        let registry = crate::capability::CapabilityRegistry::builder()
            .with_modules(modules)
            .with_index(&index)
            .build()
            .unwrap();
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        let html = action(&ctx, "issue", "I0001").render();
        assert!(html.contains("has no devtask.start"), "{html}");
        assert!(!html.contains("data-mj-implement="), "{html}");
    }
}
