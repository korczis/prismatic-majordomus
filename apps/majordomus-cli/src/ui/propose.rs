//! Proposing an intent from the Intent workspace: the form of `intents.propose`.
//!
//! The first step of intent-driven development is a sentence, and until this panel that
//! sentence could be written only in a terminal. The form is the capability's own: its route
//! and whether this reader is offered it come from the capability's declaration
//! ([`super::peers::offer`]), the controls are the two fields a person fills in, and the
//! refusal shown is the capability's. The button is rendered disabled and `share/ui/ui.js`
//! (`wirePropose`) enables it, so a page without the script, or a published snapshot, offers
//! nothing it cannot do, and says the same request for a terminal.

use crate::capability::Context;
use crate::cockpit::html::{el, El};

use super::view::{command, nothing, panel};

/// The capability the form posts to.
pub const CAPABILITY: &str = "intents.propose";

/// The panel's title: a question, as every panel of the workspace asks one (I3001).
pub const TITLE: &str = "What should become true next?";

/// The panel; `remote` says the reader is on another host, which may not write here.
pub fn form(ctx: &Context, remote: bool) -> El {
    let body = match super::peers::offer(ctx, CAPABILITY, remote) {
        Err(why) => nothing(&format!("Proposing is not offered here: {why}")),
        Ok(offer) => el("div")
            .class("mj-blocks")
            .child(controls(&offer.path))
            .child(command(
                "majordomus intent propose \"<what must become true>\"",
            )),
    };
    panel(
        TITLE,
        "One sentence, kept word for word. It becomes an intent with no milestone: planning it is the next step.",
        body,
        &[],
    )
}

fn controls(path: &str) -> El {
    let field = |label: &str, control: El, help: &str| {
        el("label")
            .class("mj-field")
            .child(el("span").class("mj-field-label").text(label))
            .child(control.class("mj-input").attr("data-mj-keep", ""))
            .child(el("span").class("mj-field-help").text(help))
    };
    el("form")
        .class("mj-blocks")
        .attr("data-mj-propose", path)
        // what a reader typed is remembered under this name when the screen is read again
        .attr("data-mj-record", CAPABILITY)
        .attr("aria-label", "Propose an intent")
        .child(field(
            "What must become true",
            el("textarea")
                .attr("name", "statement")
                .attr("rows", "3")
                .attr("required", ""),
            "Say the outcome, not the task: \"Every page answers within 100 ms\".",
        ))
        .child(field(
            "Title (optional)",
            el("input").attr("type", "text").attr("name", "title"),
            "The first line of the sentence when left empty.",
        ))
        .child(
            el("div").child(
                el("button")
                    .class("mj-btn mj-btn--accent")
                    .attr("type", "submit")
                    .flag("disabled")
                    .text("Propose this intent"),
            ),
        )
        .child(
            el("p")
                .attr("data-mj-propose-said", "")
                .attr("aria-live", "polite")
                .flag("hidden"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    #[test]
    fn the_form_is_the_capabilitys_own_and_waits_for_the_script() {
        let repo = SyntheticRepository::planned();
        let html = form(&repo.context().expect("a context"), false).render();
        assert!(
            html.contains("data-mj-propose=\"/api/v1/intents/propose\""),
            "{html}"
        );
        for name in ["statement", "title"] {
            assert!(html.contains(&format!("name=\"{name}\"")), "{html}");
        }
        let button = &html[html.find("<button").expect("a button")..];
        assert!(button[..button.find('>').unwrap()].contains("disabled"));
        assert!(html.contains("majordomus intent propose"), "{html}");
    }

    #[test]
    fn a_reader_on_another_host_is_told_why_and_handed_no_form() {
        let repo = SyntheticRepository::planned();
        let html = form(&repo.context().expect("a context"), true).render();
        assert!(!html.contains("<form"), "{html}");
        assert!(html.contains("not offered here"), "{html}");
    }
}
