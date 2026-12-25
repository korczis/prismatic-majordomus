//! Values: a tile with one, a list of named ones, a row of them, a share, and a history.

use crate::cockpit::html::{el, El, Node};

/// One KPI tile: what is measured, its value, and where the value came from.
pub struct Tile {
    /// What the value is.
    pub label: String,
    /// The value: a number, a word, or a badge.
    pub value: El,
    /// Where it was read from. A figure without it is a vanity metric, so it is not optional.
    pub source: El,
    /// The tooltip: the source in full, or why there is no value.
    pub title: Option<String>,
}

impl Tile {
    /// A tile whose value and source are text.
    pub fn new(
        label: impl Into<String>,
        value: impl Into<String>,
        source: impl Into<String>,
    ) -> Self {
        Tile {
            label: label.into(),
            value: el("span").class("mj-kpi-value").text(value),
            source: el("span").class("mj-kpi-source").text(source),
            title: None,
        }
    }

    /// The same tile with `badge` as its value.
    pub fn badge(mut self, badge: El) -> Self {
        self.value = el("span").class("mj-kpi-value").child(badge);
        self
    }

    /// The same tile with this value.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = el("span").class("mj-kpi-value").text(value);
        self
    }

    /// The same tile with words where a number would stand: drawn smaller, so they fit.
    pub fn words(mut self, words: impl Into<String>) -> Self {
        self.value = el("span")
            .class("mj-kpi-value mj-kpi-value--words")
            .text(words);
        self
    }

    /// With a tooltip.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// The inside of a tile. [`kpis`] sets it on its card.
pub fn kpi(t: Tile) -> El {
    el("span")
        .class("mj-kpi-body")
        .attr_if("title", t.title)
        .child(el("span").class("mj-kpi-label").text(t.label))
        .child(t.value)
        .child(t.source)
}

/// A tile that leads to the page explaining its value.
pub fn kpi_link(tile: El, href: &str) -> El {
    el("a").class("mj-kpi-link").attr("href", href).child(tile)
}

/// A group of tiles, each on a card, as many side by side as fit. No tile, no group: an empty
/// frame reads as a value that failed to load.
pub fn kpis(label: Option<&str>, tiles: Vec<El>) -> Option<El> {
    (!tiles.is_empty()).then(|| {
        el("ul")
            .class("mj-kpis")
            .attr_if("aria-label", label)
            .children(tiles.into_iter().map(|t| el("li").class("mj-kpi").child(t)))
    })
}

/// Names and their values, one row each.
pub fn facts(rows: Vec<(&str, Node)>) -> El {
    rows.into_iter()
        .fold(el("dl").class("mj-facts"), |list, (key, value)| {
            list.child(el("dt").class("mj-facts-key").text(key))
                .child(el("dd").class("mj-facts-value").node(value))
        })
}

/// Names and their values, each pair on a tile of its own: for a few short values read at a
/// glance rather than down a column.
pub fn fact_tiles(pairs: impl IntoIterator<Item = El>) -> El {
    el("dl").class("mj-fact-tiles").children(pairs)
}

/// One pair of [`fact_tiles`].
pub fn fact(name: impl Into<String>, value: El) -> El {
    el("div")
        .class("mj-fact")
        .child(el("dt").text(name))
        .child(el("dd").child(value))
}

/// A table with a header row. The wrapper scrolls, so it is in the tab order: a scrolling
/// region only a pointer can reach is the defect WCAG 2.1.1 names.
pub fn table(headers: &[&str], rows: Vec<El>) -> El {
    let head = headers.iter().fold(el("tr"), |r, h| {
        r.child(el("th").attr("scope", "col").text(*h))
    });
    el("div")
        .class("mj-table-wrap")
        .attr("tabindex", "0")
        .child(
            el("table")
                .class("mj-table")
                .child(el("thead").child(head))
                .child(el("tbody").children(rows)),
        )
}

/// How much of a whole is done: a bar, and the two numbers it is a picture of. With no whole
/// there is no bar, and with no numbers it says so.
pub fn meter(done: Option<u64>, total: Option<u64>) -> El {
    let words = |t: String| el("span").class("mj-meter-text").text(t);
    let (Some(d), Some(t)) = (done, total) else {
        return words("unknown".into());
    };
    if t == 0 {
        return words(format!("{d} of {t}"));
    }
    // a length, not a style: the width is an attribute of the drawing, as on the site
    let bar = el("svg")
        .class("mj-meter")
        .attr("viewBox", "0 0 100 4")
        .attr("preserveAspectRatio", "none")
        .attr("aria-hidden", "true")
        .child(
            el("rect")
                .class("mj-meter-fill")
                .attr("width", (d.min(t) * 100 / t).to_string())
                .attr("height", "4")
                .attr("rx", "2"),
        );
    el("span")
        .class("mj-meter-row")
        .child(bar)
        .child(words(format!("{d} of {t}")))
}

/// One dated entry of a [`timeline`].
pub struct Moment {
    /// When, as a machine reads it.
    pub at: String,
    /// When, as a person reads it.
    pub shown: String,
    /// What.
    pub title: String,
    /// The rest of it.
    pub detail: El,
}

/// Dated entries in the order given.
pub fn timeline(entries: Vec<Moment>) -> El {
    el("ol")
        .class("mj-timeline")
        .children(entries.into_iter().map(|m| {
            el("li")
                .class("mj-timeline-item")
                .child(
                    el("span")
                        .class("mj-timeline-dot")
                        .attr("aria-hidden", "true"),
                )
                .child(
                    el("div")
                        .class("mj-timeline-body")
                        .child(el("span").class("mj-timeline-title").text(m.title))
                        .child(m.detail),
                )
                .child(
                    el("time")
                        .class("mj-timeline-when")
                        .attr("datetime", m.at)
                        .text(m.shown),
                )
        }))
}

/// One line of a [`log`].
pub struct Line {
    /// When it was written, as a machine reads it.
    pub at: String,
    /// The stream it came from.
    pub stream: String,
    /// What it says.
    pub text: String,
}

/// What a run wrote, line by line, in a box that scrolls inside itself; a reader on a keyboard
/// can reach it.
pub fn log(lines: Vec<Line>) -> El {
    if lines.is_empty() {
        return super::empty("It wrote nothing.");
    }
    el("div")
        .class("mj-log")
        .attr("tabindex", "0")
        .attr("role", "group")
        .attr("aria-label", "Output")
        .children(lines.into_iter().map(|l| {
            el("div")
                .class("mj-log-line")
                .child(
                    el("time")
                        .class("mj-log-time")
                        .attr("datetime", l.at.clone())
                        .text(l.at),
                )
                .child(
                    el("span")
                        .class(format!(
                            "mj-log-stream mj-log-stream--{}",
                            super::css_word(&l.stream)
                        ))
                        .text(l.stream),
                )
                .child(el("span").class("mj-log-text").text(l.text))
        }))
}
