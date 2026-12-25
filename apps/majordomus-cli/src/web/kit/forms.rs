//! The filter bar above a list: a search, the choices beside it, and the way back to no filter.

use crate::cockpit::html::{el, El};
use crate::ui::icons::icon;

/// One option of a [`select`].
pub struct Choice {
    /// What is submitted.
    pub value: String,
    /// What is shown.
    pub label: String,
}

/// A labelled choice among `options`, with "any" first. The one `picked` stays picked.
pub fn select(name: &str, label: &str, options: Vec<Choice>, picked: Option<&str>) -> El {
    el("label")
        .class("mj-filter")
        .child(el("span").class("mj-filter-label").text(label))
        .child(
            el("select")
                .class("mj-control")
                .attr("name", name)
                .child(el("option").attr("value", "").text("any"))
                .children(options.into_iter().map(|o| {
                    el("option")
                        .attr_if(
                            "selected",
                            (picked == Some(o.value.as_str())).then_some("selected"),
                        )
                        .attr("value", o.value)
                        .text(o.label)
                })),
        )
}

/// A labelled search field named `q`.
pub fn search(id: &str, label: &str, placeholder: &str, value: &str) -> El {
    el("label")
        .class("mj-filter mj-filter--search")
        .attr("for", id)
        .child(el("span").class("mj-filter-label").text(label))
        .child(
            el("span")
                .class("mj-control-with-icon")
                .child(icon("search"))
                .child(
                    el("input")
                        .class("mj-control")
                        .attr("id", id)
                        .attr("type", "search")
                        .attr("name", "q")
                        .attr("placeholder", placeholder)
                        .attr("value", value),
                ),
        )
}

/// The bar: a form that is only a link to `action` with what was picked, so a filtered list is
/// an address. `keep` are parameters set elsewhere on the page that a submit must not drop;
/// `clear` is where no filter is, offered while one is in force.
pub fn filters(
    action: &str,
    fields: Vec<El>,
    keep: Vec<(&str, String)>,
    clear: Option<&str>,
) -> El {
    el("form")
        .class("mj-filterbar")
        .attr("role", "search")
        .attr("method", "get")
        .attr("action", action)
        .children(keep.into_iter().map(|(name, value)| {
            el("input")
                .attr("type", "hidden")
                .attr("name", name)
                .attr("value", value)
        }))
        .children(fields)
        .child(
            el("div")
                .class("mj-filter-actions")
                .child(
                    el("button")
                        .class("mj-button mj-button--primary")
                        .attr("type", "submit")
                        .text("Apply"),
                )
                .children(
                    clear.map(|href| el("a").class("mj-button").attr("href", href).text("Clear")),
                ),
        )
}
