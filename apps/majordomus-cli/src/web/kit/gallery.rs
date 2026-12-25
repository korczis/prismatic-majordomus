//! Every component of the kit, drawn once with plausible content: the one registry behind the
//! page that shows them (`/ui/components`), the property tests that attack them and the
//! benchmark that times them (`benches/kit.rs`). A component missing here fails
//! `every_component_is_drawn_tested_and_measured`, so none is added without all three.

use super::*;
use crate::cockpit::html::{el, text, El};

/// Where a sample's links lead: the page that shows it, so none of them is dead.
const HERE: &str = "/ui/components";

/// The rows of a listing's sample.
const ROWS: usize = 8;

/// One component as the gallery draws it.
pub struct Sample {
    /// The component's function, which is its name.
    pub name: &'static str,
    /// It, with plausible content.
    pub draw: fn() -> El,
}

fn words(n: usize) -> El {
    el("span").text(format!("entry {n}"))
}

/// Every component, in the kit's own order.
pub fn gallery() -> &'static [Sample] {
    GALLERY
}

const GALLERY: &[Sample] = &[
    Sample {
        name: "page_head",
        draw: || {
            page_head(PageHead {
                title: "Plan".into(),
                sub: Some("What is next.".into()),
                actions: vec![more(HERE, "Open", "the plan")],
                ..Default::default()
            })
        },
    },
    Sample {
        name: "panel",
        draw: || panel(Panel::new("Plan", words(1)).sub("What is next.")),
    },
    Sample {
        name: "deferred",
        draw: || deferred("Plan", "What is next.", HERE, HERE),
    },
    Sample {
        name: "more",
        draw: || more(HERE, "Open", "the plan"),
    },
    Sample {
        name: "grid",
        draw: || grid((0..8).map(words).collect()),
    },
    Sample {
        name: "wide",
        draw: || wide(words(1)),
    },
    Sample {
        name: "stack",
        draw: || stack((0..8).map(words).collect()),
    },
    Sample {
        name: "kpi",
        draw: || kpi(Tile::new("Ready", "42", "plan.status")),
    },
    Sample {
        name: "kpi_link",
        draw: || kpi_link(words(1), HERE),
    },
    Sample {
        name: "kpis",
        draw: || {
            let tiles = (0..6)
                .map(|n| kpi(Tile::new("Ready", n.to_string(), "plan.status")))
                .collect();
            kpis(Some("The plan"), tiles).expect("six tiles")
        },
    },
    Sample {
        name: "facts",
        draw: || facts((0..8).map(|_| ("Owner", text("the plan"))).collect()),
    },
    Sample {
        name: "fact",
        draw: || fact("Owner", words(1)),
    },
    Sample {
        name: "fact_tiles",
        draw: || fact_tiles((0..8).map(|n| fact("Owner", words(n)))),
    },
    Sample {
        name: "table",
        draw: || {
            let row = |n| el("tr").child(el("td").child(words(n))).child(el("td"));
            table(&["Issue", "Status"], (0..ROWS).map(row).collect())
        },
    },
    Sample {
        name: "meter",
        draw: || meter(Some(3), Some(8)),
    },
    Sample {
        name: "timeline",
        draw: || {
            let moment = |n| Moment {
                at: "2026-12-25".into(),
                shown: "today".into(),
                title: format!("move {n}"),
                detail: words(n),
            };
            timeline((0..ROWS).map(moment).collect())
        },
    },
    Sample {
        name: "badge",
        draw: || badge("ok", "ready"),
    },
    Sample {
        name: "word_badge",
        draw: || word_badge("ready"),
    },
    Sample {
        name: "tag",
        draw: || tag("rust"),
    },
    Sample {
        name: "alert",
        draw: || alert("warn", "not current"),
    },
    Sample {
        name: "empty",
        draw: || empty("nothing here"),
    },
    Sample {
        name: "select",
        draw: || {
            let option = |n: usize| Choice {
                value: n.to_string(),
                label: format!("status {n}"),
            };
            select("status", "Status", (0..8).map(option).collect(), Some("3"))
        },
    },
    Sample {
        name: "search",
        draw: || search("kit-search", "Search", "a title", "kit"),
    },
    Sample {
        name: "filters",
        draw: || {
            let fields = vec![search("kit-filter", "Search", "a title", "kit")];
            filters(HERE, fields, vec![("page", "2".into())], Some(HERE))
        },
    },
    Sample {
        name: "breadcrumbs",
        draw: || breadcrumbs(&[("UI".into(), Some(HERE.into())), ("Plan".into(), None)]),
    },
    Sample {
        name: "tabs",
        draw: || {
            let tab = |n: u64| Tab {
                label: format!("part {n}"),
                count: Some(n),
                href: format!("?part={n}"),
                current: n == 1,
            };
            tabs("Parts", (0..5).map(tab).collect())
        },
    },
    Sample {
        name: "pagination",
        draw: || pagination(Window::new(7, ROWS, 950), |n| format!("?page={n}")),
    },
    Sample {
        name: "log",
        draw: || {
            let line = |n| Line {
                at: "2026-12-25T12:00:00Z".into(),
                stream: "stdout".into(),
                text: format!("line {n}"),
            };
            log((0..ROWS).map(line).collect())
        },
    },
];
