//! Components: every part this product's pages are composed of, drawn live, with what proves it.
//! Read from `design.components`, which reads the kit's own source; nothing here names a
//! component, so one added to the kit is on this page the day it is built.

use serde_json::Value;

use crate::capability::Context;
use crate::cockpit::html::{el, El};

use super::shell::View;
use super::source::{ask, Source};
use super::view::{command, hero, kpi, kpi_count, list, panel, text, unanswered, wide};

/// The route of the screen.
pub const ROUTE: &str = "/ui/components";

const KIT: Source = Source::of("design.components");

/// Where a file of this product is read.
const SOURCE: &str = "https://github.com/korczis/prismatic-majordomus/blob/master";

/// The components a page has one of, so a second would be a second page head or a request for a
/// panel there is not: their markup is shown instead of drawn.
const ONE_TO_A_PAGE: &[&str] = &["page_head", "deferred"];

/// The Components screen.
pub fn screen(ctx: &Context) -> View {
    let kit = ask(ctx, KIT);
    let top = hero(
        "layers",
        "violet",
        "Components",
        "Every part these pages are composed of, drawn live, with what proves it.",
        "One kit draws the UI and the Cockpit. Each part names the tests that run it, the property tests that hold it for generated input, and its benchmark.",
        vec![
            kpi_count("Components", &kit.read("/components")),
            kpi("Run by a test", &kit.read("/tested")),
            kpi("Held by a property", &kit.read("/held")),
        ],
    );
    let grid = el("div")
        .class("mj-panels")
        .children(unanswered(&kit).map(|why| wide(panel("Components", "", why, &[&kit]))))
        .children(list(&kit, "/components").iter().map(|c| {
            wide(panel(
                &text(c, "name"),
                &text(c, "summary"),
                component(c),
                &[&kit],
            ))
            .attr("id", format!("component-{}", text(c, "name")))
        }));
    View::new(
        "Components",
        el("div").class("mj-blocks").child(top).child(grid),
    )
}

fn component(c: &Value) -> El {
    let (name, markup) = (text(c, "name"), text(c, "markup"));
    let sample = if ONE_TO_A_PAGE.contains(&name.as_str()) {
        el("pre").class("mj-pre").attr("tabindex", "0").text(markup)
    } else {
        el("div").attr("data-sample", name.clone()).raw(markup)
    };
    let path = text(c, "path");
    let line = c.get("line").and_then(Value::as_u64).unwrap_or(1);
    let bench = name.clone();
    el("div")
        .class("mj-blocks")
        .child(sample)
        .child(
            el("p").child(
                el("a")
                    .class("mj-link")
                    .attr("href", format!("{SOURCE}/{path}#L{line}"))
                    .text(format!("{path}:{line}")),
            ),
        )
        .child(proof("Tests", c, "tests"))
        .child(proof("Holds for generated input", c, "properties"))
        .child(command(&format!(
            "cargo bench --bench kit -- '^kit/{bench}$'"
        )))
}

/// The tests under one heading, their names read as the sentences they are.
fn proof(heading: &str, c: &Value, key: &str) -> El {
    let names = c.get(key).and_then(Value::as_array);
    let names: Vec<&str> = names
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut summary =
        el("details").child(el("summary").text(format!("{heading}: {}", names.len())));
    if !names.is_empty() {
        summary = summary
            .child(el("ul").children(names.iter().map(|n| el("li").text(n.replace('_', " ")))));
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    #[test]
    fn every_component_is_on_the_page_with_its_proof() {
        let repo = SyntheticRepository::small().expect("a repository");
        let html = screen(&repo.context().expect("a context")).main.render();
        for c in crate::web::kit::components() {
            assert!(
                html.contains(&format!("id=\"component-{}\"", c.name)),
                "{} is not on the page",
                c.name
            );
            let drawn = html.contains(&format!("data-sample=\"{}\"", c.name));
            assert_eq!(
                drawn,
                !ONE_TO_A_PAGE.contains(&c.name.as_str()),
                "{}",
                c.name
            );
            assert!(html.contains(&c.tests[0].replace('_', " ")), "{}", c.name);
        }
        assert_eq!(html.matches("<h1").count(), 1, "one page head is drawn");
    }

    #[test]
    fn a_component_nothing_proves_says_zero() {
        let html = component(&serde_json::json!({ "name": "x", "markup": "<b>x</b>" })).render();
        assert!(html.contains("Tests: 0"), "{html}");
        assert!(!html.contains("<ul"), "{html}");
    }
}
