//! The UI's components: the hero band of a screen, its KPI group, a panel, a donut, a
//! timeline and a meter. Each is a function of readings (`super::source`), never of a value
//! of its own, and each says where it read from.
//!
//! The source of a value is shown in the UI itself — a tile's title, and the screen's one
//! "Sources" disclosure at its foot, which names every capability its panels read, once, with
//! its time (I2912). Each panel declares its sources in place; the frame takes the lines out of
//! the panels and gathers them, so no panel carries a footer of its own. The UI is its own
//! product; the Cockpit is its low-level reference, so each source carries one quiet
//! "technical view" link to the Cockpit's page for that capability, for the reader who wants
//! the registry behind a value. An object a screen names and the UI has no
//! screen of its own for — a document, a test, a declaring file, an ADR — leads to the
//! Cockpit's page for that object, its technical view, and only when the index holds it.
//! Nothing else leads there (ADR 0135: the diagnostic view of the capability, object or graph
//! a panel read).
//!
//! Every entity a screen names is a link: to the UI's own screen or inspector for it when
//! there is one, to its technical view when there is not, and to the address its source gives
//! when it lives elsewhere. A value a source does not have is said as `none`, never left blank,
//! and a list cut short says how much is left out and where the rest is.
//!
//! Charts are drawn here as SVG, on the server: they are complete without JavaScript, they
//! carry their numbers as text beside them, and they draw only what a capability answered —
//! a series nobody measured is not drawn at all.

use serde_json::Value;

use crate::capability::Context;
use crate::cockpit::html::{el, El};
use crate::cockpit::view::word_badge;

use super::icons::icon;
use super::source::{Answer, Availability, Reading};

/// The tones the design system declares for a glyph or a series (`share/design/tokens.yaml`,
/// `tones`). A component takes one by name; nothing here names a colour.
pub const TONES: &[&str] = &["blue", "violet", "green", "cyan", "orange", "rose"];

// ---------------------------------------------------------------- the hero

/// The hero band every screen opens with: the screen's glyph, its title, one line saying
/// what it is for, one sentence of lead, and the group of KPI tiles beside them.
pub fn hero(glyph: &str, tone: &str, title: &str, tagline: &str, lead: &str, kpis: Vec<El>) -> El {
    hero_of(None, glyph, tone, title, tagline, lead, kpis)
}

/// The hero of a screen that shows one record: the record's title is the heading, and the
/// screen's own name stands above it as the eyebrow, so the page says first what it is about.
pub fn hero_under(
    eyebrow: &str,
    glyph: &str,
    tone: &str,
    title: &str,
    tagline: &str,
    lead: &str,
    kpis: Vec<El>,
) -> El {
    hero_of(Some(eyebrow), glyph, tone, title, tagline, lead, kpis)
}

fn hero_of(
    eyebrow: Option<&str>,
    glyph: &str,
    tone: &str,
    title: &str,
    tagline: &str,
    lead: &str,
    kpis: Vec<El>,
) -> El {
    let heading = el("h1")
        .attr("id", "mj-ui-title")
        .class("mj-ui-title")
        .text(title);
    let heading = match eyebrow {
        Some(eyebrow) => el("div")
            .class("mj-ui-hero-titles")
            .child(el("p").class("mj-ui-eyebrow").text(eyebrow))
            .child(heading),
        None => heading,
    };
    el("section")
        .class("mj-ui-hero")
        .attr("aria-labelledby", "mj-ui-title")
        .child(
            el("div")
                .class("mj-ui-hero-text")
                .child(
                    el("div")
                        .class("mj-ui-hero-heading")
                        .child(
                            el("span")
                                .class(format!("mj-ui-hero-glyph mj-tone--{tone}"))
                                .child(icon(glyph)),
                        )
                        .child(heading),
                )
                .child(el("p").class("mj-ui-tagline").text(tagline))
                .child(el("p").class("mj-ui-lead").text(lead)),
        )
        .child(
            el("div")
                .class("mj-ui-hero-art")
                .attr("aria-hidden", "true")
                .raw(super::shell::MARK),
        )
        .child(
            el("ul")
                .class("mj-ui-hero-kpis")
                .attr("aria-label", format!("{title} at a glance"))
                .children(
                    kpis.into_iter()
                        .map(|k| el("li").class("mj-ui-kpi-item").child(k)),
                ),
        )
}

/// One KPI tile of a hero group: a label, the value the reading holds and, as its title,
/// where the value was read from.
pub fn kpi(label: &str, reading: &Reading) -> El {
    kpi_with(label, reading, shown(reading), None)
}

/// A KPI tile whose value is the length of the list or map at the reading's pointer: the
/// one count a screen may take of an answer, because it is the answer's own size.
pub fn kpi_count(label: &str, reading: &Reading) -> El {
    let value = match &reading.state {
        Availability::Available(Value::Array(items)) => items.len().to_string(),
        Availability::Available(Value::Object(map)) => map.len().to_string(),
        _ => shown(reading),
    };
    kpi_with(label, reading, value, None)
}

/// A KPI tile whose value is a state word, drawn with its status.
pub fn kpi_state(label: &str, reading: &Reading) -> El {
    let badge = reading
        .text()
        .filter(|w| !w.is_empty())
        .map(|w| word_badge(&w));
    kpi_with(label, reading, shown(reading), badge)
}

/// A KPI tile for a figure this process did not observe, and why: never a `0` and never a
/// `no`, because a runtime that is not here measured nothing (a published snapshot's runner
/// is on no mesh, a checkout may run no forge). The reason is the answer's own word.
pub fn kpi_not_observed(label: &str, reason: &str, reading: &Reading) -> El {
    el("span")
        .class("mj-ui-kpi")
        .attr(
            "title",
            format!("not observed: {reason}; read from {}", reading.cite()),
        )
        .child(el("span").class("mj-ui-kpi-label").text(label))
        .child(el("span").class("mj-ui-kpi-value").text("not observed"))
        .child(el("span").class("mj-ui-kpi-source").text(reading.cite()))
}

/// The body of a panel whose subject this process did not observe, with the reason the
/// source gave: an unobserved subject is said in words, never drawn as an empty one.
pub fn not_observed(subject: &str, reason: &str) -> El {
    el("p")
        .class("mj-ui-empty")
        .child(word_badge("unknown"))
        .nodes(super::prose::label(&format!(
            " {subject} was not observed here: {reason}"
        )))
}

fn kpi_with(label: &str, reading: &Reading, value: String, badge: Option<El>) -> El {
    el("span")
        .class("mj-ui-kpi")
        .attr("title", format!("read from {}", reading.cite()))
        .child(el("span").class("mj-ui-kpi-label").text(label))
        .child(match badge {
            Some(b) => el("span").class("mj-ui-kpi-value").child(b),
            None => el("span").class("mj-ui-kpi-value").text(value),
        })
        .child(el("span").class("mj-ui-kpi-source").text(reading.cite()))
}

/// What a reading shows: its value, or which way it is missing. A number is shown as the
/// source gave it, rounded to two places when it is a fraction.
pub fn shown(r: &Reading) -> String {
    match &r.state {
        Availability::Available(Value::String(s)) => s.clone(),
        Availability::Available(Value::Number(n)) => number(n),
        Availability::Available(Value::Bool(b)) => if *b { "yes" } else { "no" }.into(),
        Availability::Available(v) => v.to_string(),
        Availability::Absent => "none".into(),
        Availability::Failed(_) => "not answered".into(),
    }
}

fn number(n: &serde_json::Number) -> String {
    // an integer is written as the source wrote it; only a fraction is rounded
    match n.as_f64() {
        Some(f) if n.is_f64() => {
            let s = format!("{f:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        _ => n.to_string(),
    }
}

// ---------------------------------------------------------------- panels

/// A panel: a heading, one line under it, the body, and the lines naming its sources, which
/// the screen's one disclosure gathers ([`disclose_sources`]).
pub fn panel(title: &str, sub: &str, body: El, answers: &[&Answer]) -> El {
    panel_to(title, sub, None, body, answers)
}

/// A panel that leads to the screen holding the whole of what it summarises: its heading
/// carries "View all", as every panel of the owner's references does.
pub fn panel_to(title: &str, sub: &str, more: Option<&str>, body: El, answers: &[&Answer]) -> El {
    let heading = el("h2").class("mj-ui-panel-title").text(title);
    headed(title, heading, sub, more, body, answers)
}

/// A panel about one record: its heading is `title` and the record's id, which leads to it.
pub fn panel_about(title: &str, id: El, name: &str, sub: &str, body: El, of: &[&Answer]) -> El {
    let heading = el("h2")
        .class("mj-ui-panel-title")
        .text(format!("{title} "));
    headed(
        &format!("{title} {name}"),
        heading.child(id),
        sub,
        None,
        body,
        of,
    )
}

fn headed(
    title: &str,
    heading: El,
    sub: &str,
    more: Option<&str>,
    body: El,
    answers: &[&Answer],
) -> El {
    let mut head = el("header").class("mj-ui-panel-head").child(
        el("div")
            .class("mj-ui-panel-heading")
            .child(heading)
            .child(el("p").class("mj-ui-panel-sub").text(sub)),
    );
    if let Some(href) = more {
        head = head.child(
            el("a")
                .class("mj-ui-more")
                .attr("href", href)
                .attr("aria-label", format!("View all: {title}"))
                .child(el("span").text("View all"))
                .child(icon("arrow-right")),
        );
    }
    el("section")
        .class("mj-ui-panel")
        .attr("aria-label", title)
        .child(head)
        .child(el("div").class("mj-ui-panel-body").child(body))
        .children(sources(answers))
}

/// A KPI tile that leads to the screen explaining its value.
pub fn kpi_to(tile: El, href: &str) -> El {
    el("a")
        .class("mj-ui-kpi-anchor")
        .attr("href", href)
        .child(tile)
}

/// A row of KPI tiles outside a hero, each in its own list item.
pub fn strip(tiles: Vec<El>) -> El {
    el("ul").class("mj-ui-strip").children(
        tiles
            .into_iter()
            .map(|k| el("li").class("mj-ui-kpi-item").child(k)),
    )
}

/// A wide panel, spanning the grid.
pub fn wide(panel: El) -> El {
    el("div").class("mj-ui-span").child(panel)
}

/// The attribute a source line carries while its reading is not of the repository as it is
/// now. The page's script reads the screen again shortly when it finds one.
pub const CATCHING_UP: &str = "data-catching-up";

/// The attribute every source line carries, its value naming the source it cites: the
/// capability, and its input when it has one. The frame takes the lines out of the panels by
/// it and gathers them into the screen's one disclosure, each source once ([`disclose_sources`]);
/// `ui.js` does the same for a panel fetched into a screen after it painted (I2912).
pub const CITES: &str = "data-source";

/// What a source line cites: the capability alone when it was asked with no input.
fn cited(a: &Answer) -> String {
    match a.source.input {
        "{}" => a.source.capability.to_string(),
        input => format!("{} {input}", a.source.capability),
    }
}

/// The sources of a panel, one line each: the capability and how long it took, then every
/// other way to ask it the same question — the API route a browser opens, the command a person
/// types, the MCP tool an agent calls — and its technical reference in the Cockpit. Each is
/// the capability's own declaration, as `capabilities.describe` answered it. The panel holds
/// its lines only until the screen is framed: [`disclose_sources`] takes them by [`CITES`].
pub fn sources(answers: &[&Answer]) -> Vec<El> {
    let mut lines = Vec::new();
    for a in answers {
        let mut line = el("p")
            .class("mj-ui-source")
            .attr(CITES, cited(a))
            .child(
                el("span")
                    .class("mj-ui-source-name")
                    .text(a.source.capability),
            )
            .child(
                el("span")
                    .class("mj-ui-dim")
                    .text(format!("{} ms", a.took.as_millis())),
            );
        // a reading that is not simply current says so, and one a newer reading is about to
        // replace marks its line, which is what the page's script reads the screen again for
        if let Some(note) = a.standing.note() {
            line = line.child(el("span").class("mj-ui-dim").text(note));
        }
        if a.standing.catching_up() {
            line = line.attr(CATCHING_UP, "");
        }
        if let Some(path) = &a.exposure.get {
            line = line.child(chip_link("API", path, "open the same answer as JSON"));
        }
        if let Some(cli) = &a.exposure.cli {
            line = line.child(chip("CLI", cli));
        }
        if let Some(tool) = &a.exposure.mcp {
            line = line.child(chip("MCP", tool));
        }
        line = line.child(
            el("a")
                .class("mj-ui-technical")
                .attr("href", technical(a.source.capability))
                .attr("title", "the capability behind this value, in the Cockpit")
                .text("technical view"),
        );
        lines.push(line);
    }
    lines
}

/// The screen with its sources as one disclosure at its foot (I2912): every line its panels
/// cited, taken out of them by [`CITES`] in the order the panels stand, each source once —
/// several panels read from one answer name it one time — under a closed `<details>` whose
/// summary counts them. A screen that cited nothing is returned as it is. The count is
/// written in `data-source-count`, which `ui.js` keeps when a panel fetched later hands the
/// disclosure its lines.
pub fn disclose_sources(main: El) -> El {
    let mut main = main;
    let mut seen = std::collections::BTreeSet::new();
    let lines: Vec<El> = main
        .take(CITES)
        .into_iter()
        .filter_map(|(cited, line)| seen.insert(cited).then_some(line))
        .collect();
    if lines.is_empty() {
        return main;
    }
    main.child(
        el("details")
            .class("mj-ui-sources")
            .child(
                el("summary")
                    .class("mj-ui-sources-summary")
                    .text("Sources")
                    .child(
                        el("span")
                            .class("mj-ui-dim")
                            .text(" · ")
                            .child(
                                el("span")
                                    .attr("data-source-count", "")
                                    .text(lines.len().to_string()),
                            )
                            .text(" read for this screen"),
                    ),
            )
            .child(el("div").class("mj-ui-source-list").children(lines)),
    )
}

fn chip(kind: &str, value: &str) -> El {
    el("span")
        .class("mj-ui-chip")
        .child(el("span").class("mj-ui-chip-kind").text(kind))
        .child(el("code").class("mj-ui-chip-value").text(value))
}

fn chip_link(kind: &str, href: &str, title: &str) -> El {
    el("a")
        .class("mj-ui-chip mj-ui-chip--link")
        .attr("href", href)
        .attr("title", title)
        .child(el("span").class("mj-ui-chip-kind").text(kind))
        .child(el("code").class("mj-ui-chip-value").text(href))
}

/// The Cockpit's page for a capability: the low-level reference behind a value.
pub fn technical(capability: &str) -> String {
    format!("{}/capabilities/{capability}", crate::cockpit::PREFIX)
}

/// The Cockpit's page for one object of the index: the technical view of something a screen
/// names and has no screen of its own for.
pub fn object_href(uri: &str) -> String {
    format!(
        "{}/object?uri={}",
        crate::cockpit::PREFIX,
        crate::http::router::percent_encode(uri)
    )
}

/// An object the index holds, as a link to its technical view, labelled as the screen names
/// it. The caller knows the index holds it, because the source that named it said so (a
/// rule's own `uri`, a test reported `present`); [`object_if`] asks when nothing said.
pub fn object(uri: &str, label: impl Into<String>) -> El {
    el("a")
        .class("mj-ui-link mj-ui-mono")
        .attr("href", object_href(uri))
        .attr(
            "title",
            format!("{uri}: its technical view, in the Cockpit"),
        )
        .text(label)
}

/// [`object`] when the index holds `uri`, the label as text when it does not, so no link
/// leads to a page that answers 404, and `none` when there is no label at all. Whether the
/// index holds it is asked of `objects.get`, the capability every surface resolves a URI with
/// (ADR 0012), never read from the index beside it. Asked as a reading, like every source of
/// a screen (`project.no-screen-waits-for-a-source`): an object whose first reading has not
/// arrived is its label as text until it has.
pub fn object_if(ctx: &Context, uri: &str, label: &str) -> El {
    if label.is_empty() {
        return none();
    }
    match ctx
        .read("objects.get", serde_json::json!({ "uri": uri }))
        .value
    {
        Ok(_) => object(uri, label),
        Err(_) => el("span").class("mj-ui-mono").text(label),
    }
}

/// An object as its source names it: a link to its technical view when the source gave its
/// URI, its label as text when it gave none, and `none` when it gave no label either.
pub fn object_or(uri: &str, label: &str) -> El {
    match (uri.is_empty(), label.is_empty()) {
        (_, true) => none(),
        (true, false) => el("span").class("mj-ui-mono").text(label),
        (false, false) => object(uri, label),
    }
}

/// A link inside the UI, labelled.
pub fn link(href: impl Into<String>, label: impl Into<String>) -> El {
    el("a")
        .class("mj-ui-link")
        .attr("href", href.into())
        .text(label)
}

/// A link whose label is an identifier, set as code.
pub fn code_link(href: impl Into<String>, label: impl Into<String>) -> El {
    el("a")
        .class("mj-ui-link mj-ui-mono")
        .attr("href", href.into())
        .text(label)
}

/// A value a source does not have, said: `none`, never a blank cell.
pub fn none() -> El {
    el("span").class("mj-ui-dim").text("none")
}

/// A string field of an entry, or `none` when the entry has no such field or it is empty:
/// [`text`] for a cell a reader reads, where a blank would say nothing.
pub fn value(entry: &Value, key: &str) -> String {
    Some(text(entry, key))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "none".into())
}

/// What a list cut short leaves out: "the first `shown` of `total`", and where the whole list
/// is when there is a place that shows it. Nothing when nothing was left out.
pub fn more(shown: usize, total: usize, whole: Option<&str>) -> Option<El> {
    (total > shown).then(|| {
        let line = el("p").class("mj-ui-line mj-ui-dim").text(format!(
            "The first {shown} of {total}; {} more not shown here. ",
            total - shown
        ));
        match whole {
            Some(href) => line.child(link(href, "Open the whole list")),
            None => line,
        }
    })
}

/// An identifier as a fragment a page can carry: letters, digits, `-`, `_` and `.` kept,
/// anything else a `-`, so an id a source writes never breaks out of the attribute.
pub fn anchor(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// The body of a panel whose source could not answer.
pub fn unanswered(a: &Answer) -> Option<El> {
    a.value.as_ref().err().map(|reason| {
        el("p")
            .class("mj-ui-empty")
            .child(word_badge("unknown"))
            .nodes(super::prose::label(&format!(
                " {} could not answer: {reason}",
                a.source.capability
            )))
    })
}

/// A command a reader runs again, as a code block with a copy control (I3002). The code is the
/// whole command, wrapped rather than cut, selectable as text; the button copies exactly that
/// text. It is on the page hidden, and `ui.js` shows it only where a clipboard can be written,
/// so a reader without the script, or without a clipboard, is never offered a button that does
/// nothing. What the copy did is said on the button and announced by the status beside it.
pub fn command(text: &str) -> El {
    el("div")
        .class("mj-ui-command")
        .child(
            el("pre")
                .class("mj-ui-command-text")
                .child(el("code").text(text)),
        )
        .child(
            el("button")
                .attr("type", "button")
                .class("mj-btn mj-btn--sm")
                .attr("data-mj-copy", "")
                .flag("hidden")
                .text("Copy"),
        )
        .child(el("span").class("mj-sr-only").attr("role", "status"))
}

/// The attribute a move carries: a control that asks a running process to change the
/// repository. Its value is the move as [`live_only`] draws it on a published page.
pub const LIVE_MOVE: &str = "data-live-move";

/// The attribute that marks a move as a publication draws it: disabled, "live only" beside it.
pub const LIVE_ONLY: &str = "data-live-only";

/// A move as a link: `label`, leading to `href`, where a running process makes it. A
/// published page has no process behind it, so there [`live_only`] draws the same move
/// disabled and reading "live only" (I2910).
pub fn move_link(class: &str, href: &str, title: &str, label: &str) -> El {
    let published = serde_json::json!({ "class": class, "href": href, "label": label });
    el("a")
        .class(class)
        .attr("href", href)
        .attr(LIVE_MOVE, published.to_string())
        .attr("title", title)
        .text(label)
}

/// Every move of `main` as a publication draws it (I2910): a disabled control that still
/// says which move it is, and beside it "live only", a link to the route where a running
/// process makes it. A snapshot relinks that route to its page about the live UI.
pub fn live_only(main: El) -> El {
    main.replacing(LIVE_MOVE, &mut |published| {
        let published: Value = serde_json::from_str(published).ok()?;
        let field = |k: &str| {
            published
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let label = field("label");
        Some(
            el("span")
                .class("mj-ui-badges")
                .attr(LIVE_ONLY, "")
                .child(
                    el("button")
                        .attr("type", "button")
                        .class(field("class"))
                        .flag("disabled")
                        .attr("aria-disabled", "true")
                        .text(label.clone()),
                )
                .child(
                    el("a")
                        .class("mj-ui-link")
                        .attr("href", field("href"))
                        .attr(
                            "title",
                            format!("{label} is made where a running process serves this UI"),
                        )
                        .text("live only"),
                ),
        )
    })
}

/// An empty list, said in words.
pub fn nothing(what: &str) -> El {
    el("p").class("mj-ui-empty").text(what)
}

/// A state word an entry carries, or `unknown` when it carries none: an absent status is
/// never an empty badge, and never a healthy one (project.ui-derived-state).
pub fn state_word(entry: &Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(Value::as_str)
        .filter(|w| !w.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

/// A state word as its badge.
pub fn state(entry: &Value, key: &str) -> El {
    word_badge(&state_word(entry, key).to_lowercase())
}

/// A string field of an entry, or the empty string.
pub fn text(entry: &Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The list at `pointer` in an answer, or none.
pub fn list(answer: &Answer, pointer: &str) -> Vec<Value> {
    items(answer, pointer).to_vec()
}

/// The list at `pointer` in an answer, borrowed, or none: what a screen that only reads the
/// rows asks, so that a large answer (`capabilities.list` holds thousands) is not copied on
/// every request.
pub fn items<'a>(answer: &'a Answer, pointer: &str) -> &'a [Value] {
    answer
        .ok()
        .and_then(|v| v.pointer(pointer))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The Cockpit's table, reused: its wrapper scrolls and is therefore in the tab order. An
/// empty list says so instead of drawing an empty table.
pub fn table(headers: &[&str], rows: Vec<El>, empty: &str) -> El {
    if rows.is_empty() {
        return nothing(empty);
    }
    crate::cockpit::view::table(headers, rows)
}

/// A meter of `done` out of `total`, with both numbers as text: the bar is a picture of the
/// two numbers the source gave, not a percentage of its own.
pub fn meter(done: Option<u64>, total: Option<u64>) -> El {
    match (done, total) {
        (Some(d), Some(t)) if t > 0 => {
            let width = (d.min(t) * 100 / t).to_string();
            el("span")
                .class("mj-ui-meter")
                .child(
                    el("span")
                        .class("mj-ui-meter-track")
                        .attr("aria-hidden", "true")
                        .child(
                            el("span")
                                .class("mj-ui-meter-fill")
                                .attr("style", format!("width:{width}%")),
                        ),
                )
                .child(
                    el("span")
                        .class("mj-ui-meter-text")
                        .text(format!("{d} of {t}")),
                )
        }
        (Some(d), Some(t)) => el("span")
            .class("mj-ui-meter-text")
            .text(format!("{d} of {t}")),
        _ => el("span").class("mj-ui-meter-text").text("unknown"),
    }
}

// ---------------------------------------------------------------- graphs

/// A node of a relationship graph: an entity the source named, its label, the tone its
/// state is drawn in, and where clicking it leads.
pub struct GraphNode {
    /// The entity's id, as the source gave it.
    pub id: String,
    /// The label drawn on the node.
    pub label: String,
    /// The tone of the design system it is drawn in.
    pub tone: &'static str,
    /// Where it leads.
    pub href: String,
    /// `leaf` for a node drawn small and labelled only when selected; anything else is a
    /// node of the graph's main kind.
    pub kind: &'static str,
}

/// How a graph is laid out: `directed` for a dependency order, `force` for a topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Breadth-first along the edges' direction.
    Directed,
    /// Force-directed, for a topology with no order.
    Force,
}

/// A relationship graph: the nodes and the typed edges a source answered, drawn by the
/// vendored Cytoscape once the screen has painted. Without JavaScript the `fallback` — a
/// table of the same edges — is what the reader gets, and with it the graph is a second view
/// of the same data, never a different one. An edge whose end is not a node is dropped
/// rather than drawn to nothing.
///
/// Only nodes that take part in an edge are drawn: a node with no relation says nothing in a
/// graph that its row in the fallback does not say better.
pub fn graph(
    label: &str,
    layout: Layout,
    nodes: &[GraphNode],
    edges: &[(String, String)],
    fallback: El,
) -> El {
    let ids: std::collections::BTreeSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let related: std::collections::BTreeSet<&str> = edges
        .iter()
        .filter(|(a, b)| ids.contains(a.as_str()) && ids.contains(b.as_str()))
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let data = serde_json::json!({
        "layout": match layout { Layout::Directed => "directed", Layout::Force => "force" },
        "nodes": nodes.iter().filter(|n| related.contains(n.id.as_str())).map(|n| serde_json::json!({
            "id": n.id, "label": n.label, "tone": n.tone, "href": n.href, "kind": n.kind,
        })).collect::<Vec<_>>(),
        "edges": edges.iter()
            .filter(|(a, b)| ids.contains(a.as_str()) && ids.contains(b.as_str()))
            .map(|(a, b)| serde_json::json!({ "source": a, "target": b }))
            .collect::<Vec<_>>(),
    });
    el("div")
        .class("mj-ui-graph")
        .attr("data-graph", data.to_string())
        .child(
            el("div")
                .class("mj-ui-graph-canvas")
                .attr("role", "img")
                .attr("aria-label", label)
                .flag("hidden"),
        )
        .child(el("div").class("mj-ui-graph-fallback").child(fallback))
}

/// The tone a plan status is drawn in: presentation of the status word the source gave, so
/// an unknown word gets the neutral tone rather than a meaning.
pub fn status_tone(status: &str) -> &'static str {
    match status.to_ascii_uppercase().as_str() {
        "DONE" => "green",
        "ACTIVE" | "VERIFY" => "blue",
        "READY" => "cyan",
        "BLOCKED" => "rose",
        "PLANNED" => "violet",
        _ => "orange",
    }
}

// ---------------------------------------------------------------- charts

/// A donut of named counts, each in a tone of the design system, with the counts beside it
/// as a legend: a reader without the picture reads the same numbers. Segments that are
/// zero are listed and not drawn; a donut of nothing says so.
pub fn donut(center: &str, segments: &[(String, u64)]) -> El {
    let total: u64 = segments.iter().map(|(_, n)| n).sum();
    if total == 0 {
        return nothing("Nothing has been counted yet.");
    }
    // a circle of circumference 100, so a segment's dash is its share in percent
    let radius = 15.915_494_309;
    let mut offset = 25.0_f64;
    let mut svg = el("svg")
        .class("mj-ui-donut-svg")
        .attr("viewBox", "0 0 42 42")
        .attr("aria-hidden", "true")
        .child(
            el("circle")
                .class("mj-ui-donut-track")
                .attr("cx", "21")
                .attr("cy", "21")
                .attr("r", format!("{radius}")),
        );
    for (i, (_, n)) in segments.iter().enumerate() {
        if *n == 0 {
            continue;
        }
        let share = *n as f64 * 100.0 / total as f64;
        svg = svg.child(
            el("circle")
                .class(format!(
                    "mj-ui-donut-segment mj-tone--{}",
                    TONES[i % TONES.len()]
                ))
                .attr("cx", "21")
                .attr("cy", "21")
                .attr("r", format!("{radius}"))
                .attr(
                    "stroke-dasharray",
                    format!("{share:.3} {:.3}", 100.0 - share),
                )
                .attr("stroke-dashoffset", format!("{offset:.3}")),
        );
        offset -= share;
    }
    let legend = el("ul")
        .class("mj-ui-legend")
        .children(segments.iter().enumerate().map(|(i, (label, n))| {
            el("li")
                .class(format!(
                    "mj-ui-legend-item mj-tone--{}",
                    TONES[i % TONES.len()]
                ))
                .child(
                    el("span")
                        .class("mj-ui-legend-dot")
                        .attr("aria-hidden", "true"),
                )
                .child(el("span").class("mj-ui-legend-name").text(label))
                .child(el("span").class("mj-ui-legend-value").text(n.to_string()))
        }));
    el("div")
        .class("mj-ui-donut")
        .child(
            el("div").class("mj-ui-donut-figure").child(svg).child(
                el("span")
                    .class("mj-ui-donut-center")
                    .child(el("strong").text(total.to_string()))
                    .child(el("span").text(center)),
            ),
        )
        .child(legend)
}

/// The counts of an object at `pointer`, as donut segments in the order the source gave.
pub fn counts(answer: &Answer, pointer: &str) -> Vec<(String, u64)> {
    answer
        .ok()
        .and_then(|v| v.pointer(pointer))
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_u64().map(|n| (k.to_lowercase(), n)))
                .collect()
        })
        // ui-integrity: an absent object is no segments, never a zero; the donut then says nothing was counted
        .unwrap_or_default()
}

/// A vertical timeline of dated entries, newest first, as the source ordered them.
pub fn timeline(entries: Vec<(String, String, El)>) -> El {
    el("ol")
        .class("mj-ui-timeline")
        .children(entries.into_iter().map(|(when, title, detail)| {
            el("li")
                .class("mj-ui-timeline-item")
                .child(
                    el("span")
                        .class("mj-ui-timeline-dot")
                        .attr("aria-hidden", "true"),
                )
                .child(
                    el("div")
                        .class("mj-ui-timeline-body")
                        .child(el("span").class("mj-ui-timeline-title").text(title))
                        .child(detail),
                )
                .child(
                    el("time")
                        .class("mj-ui-timeline-when")
                        .attr("datetime", when.clone())
                        .text(day(&when)),
                )
        }))
}

/// The day of an RFC 3339 timestamp, as written: no clock, no zone arithmetic.
pub fn day(at: &str) -> String {
    at.split('T').next().unwrap_or(at).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::source::{Exposure, Source};
    use std::time::Duration;

    /// A move is a link where a process serves the UI, and on a published page a disabled
    /// control that says which move it is, with "live only" beside it leading to the route
    /// where it is made (I2910). An attribute that is not a move's is left as it is.
    #[test]
    fn a_published_move_reads_live_only() {
        let href = "/ui/idd?intent=i&issue=I1#move";
        let live = move_link("mj-btn mj-btn--primary", href, "start I1", "Start I1");
        let html = live.render();
        assert!(
            html.starts_with(
                "<a class=\"mj-btn mj-btn--primary\" href=\"/ui/idd?intent=i&amp;issue=I1#move\""
            ),
            "{html}"
        );
        assert!(html.ends_with(">Start I1</a>"), "{html}");
        assert!(html.contains(LIVE_MOVE), "{html}");

        let page = el("main")
            .child(el("p").child(live))
            .child(el("span").attr(LIVE_MOVE, "not a move").text("kept"));
        let published = live_only(page).render();
        assert!(
            published.contains("data-live-move=\"not a move\">kept</span>"),
            "{published}"
        );
        assert_eq!(
            published.matches(LIVE_MOVE).count(),
            1,
            "only the malformed value is left: {published}"
        );
        assert!(
            published.contains(
                "<span class=\"mj-ui-badges\" data-live-only><button type=\"button\" \
                 class=\"mj-btn mj-btn--primary\" disabled aria-disabled=\"true\">Start I1</button>"
            ),
            "{published}"
        );
        assert!(
            published.contains(
                "<a class=\"mj-ui-link\" href=\"/ui/idd?intent=i&amp;issue=I1#move\" \
                 title=\"Start I1 is made where a running process serves this UI\">live only</a>"
            ),
            "{published}"
        );
        assert!(
            !published.contains("mj-btn mj-btn--primary\" href"),
            "{published}"
        );
    }

    /// A command is a code block holding exactly its text, escaped, with a copy button the page
    /// carries hidden for the script to offer, and a status beside it for what the copy did
    /// (I3002).
    #[test]
    fn a_command_is_a_code_block_with_a_copy_button_held_back() {
        let html = command("test -n 'a <b> & c' && echo \"held\"").render();
        assert!(
            html.contains(
                "<pre class=\"mj-ui-command-text\"><code>test -n &#39;a &lt;b&gt; &amp; c&#39; &amp;&amp; echo &quot;held&quot;</code></pre>"
            ),
            "{html}"
        );
        assert!(
            html.contains("<button type=\"button\" class=\"mj-btn mj-btn--sm\" data-mj-copy hidden>Copy</button>"),
            "{html}"
        );
        assert!(html.contains("role=\"status\""), "{html}");
    }

    /// A source line whose reading is not of the repository as it is now says so and is
    /// marked for the page's script; a current reading's line carries neither.
    #[test]
    fn a_source_line_that_is_catching_up_says_so_and_is_marked() {
        use crate::capability::readings::Freshness;
        use crate::ui::source::Standing;
        let current = answer(Ok(Value::Null));
        let line = lines(&current);
        assert!(!line.contains(CATCHING_UP), "{line}");
        assert!(
            !line.contains("read "),
            "a reading taken now says no age: {line}"
        );

        let mut stale = answer(Ok(Value::Null));
        stale.standing = Standing {
            age: Some(Duration::from_secs(12)),
            freshness: Freshness::Stale,
            refreshing: true,
        };
        let line = lines(&stale);
        assert!(line.contains(CATCHING_UP), "{line}");
        assert!(
            line.contains("read 12 s ago, before the repository changed; reading again"),
            "{line}"
        );

        let mut old = answer(Ok(Value::Null));
        old.standing = Standing {
            age: Some(Duration::from_secs(30)),
            freshness: Freshness::Current,
            refreshing: false,
        };
        let line = lines(&old);
        assert!(line.contains("read 30 s ago"), "{line}");
        assert!(!line.contains(CATCHING_UP), "old is not stale: {line}");
    }

    /// The source lines of one answer, rendered.
    fn lines(a: &Answer) -> String {
        sources(&[a]).iter().map(El::render).collect()
    }

    fn answer(value: Result<Value, String>) -> Answer {
        Answer {
            source: Source::of("plan.status"),
            route: Some("GET /api/v1/plan/status".into()),
            exposure: Exposure::default(),
            value: value.map(Into::into),
            took: Duration::from_millis(5),
            standing: crate::ui::source::Standing::NOW,
        }
    }

    fn reading(value: Value) -> Reading {
        answer(Ok(serde_json::json!({ "v": value }))).read("/v")
    }

    /// A count tile counts the list or the map at its pointer, and says which way it is
    /// missing otherwise; a state tile draws the word as a badge.
    #[test]
    fn a_count_tile_counts_the_answers_own_list_or_map() {
        let list = kpi_count("Items", &reading(serde_json::json!([1, 2, 3]))).render();
        assert!(list.contains(">3<"), "{list}");
        let map = kpi_count("Keys", &reading(serde_json::json!({ "a": 1, "b": 2 }))).render();
        assert!(map.contains(">2<"), "{map}");
        let failed = answer(Err("refused".into())).read("/v");
        assert!(kpi_count("Items", &failed)
            .render()
            .contains("not answered"));
        let state = kpi_state("Health", &reading(serde_json::json!("warn"))).render();
        assert!(
            state.contains("mj-badge") && state.contains("warn"),
            "{state}"
        );
        let blank = kpi_state("Health", &reading(serde_json::json!(""))).render();
        assert!(
            !blank.contains("mj-badge"),
            "an empty word is no badge: {blank}"
        );
    }

    /// Every kind of value has one way of being shown, and a negative integer is not
    /// rounded as if it were a fraction.
    #[test]
    fn every_kind_of_value_is_shown_one_way() {
        assert_eq!(shown(&reading(serde_json::json!(true))), "yes");
        assert_eq!(shown(&reading(serde_json::json!(false))), "no");
        assert_eq!(shown(&reading(serde_json::json!(-4))), "-4");
        assert_eq!(shown(&reading(serde_json::json!(0.5))), "0.5");
        assert_eq!(shown(&reading(serde_json::json!(2.0))), "2");
        assert_eq!(shown(&reading(serde_json::json!(["a"]))), "[\"a\"]");
    }

    /// A meter of a total of zero draws no bar, only the two numbers.
    #[test]
    fn a_meter_of_nothing_draws_the_numbers_and_no_bar() {
        let html = meter(Some(0), Some(0)).render();
        assert!(
            html.contains("0 of 0") && !html.contains("mj-ui-meter-fill"),
            "{html}"
        );
        let full = meter(Some(5), Some(4)).render();
        assert!(
            full.contains("width:100%"),
            "a meter never overflows: {full}"
        );
        assert!(meter(None, Some(4)).render().contains("unknown"));
    }

    /// A graph draws only the nodes that take part in an edge between known nodes, and an
    /// edge to a node it does not have is left out rather than drawn to nowhere.
    #[test]
    fn a_graph_draws_only_related_nodes_and_known_edges() {
        let node = |id: &str| GraphNode {
            id: id.into(),
            label: id.to_uppercase(),
            tone: "blue",
            href: format!("/ui/roadmap#{id}"),
            kind: "milestone",
        };
        let html = graph(
            "Milestones",
            Layout::Directed,
            &[node("a"), node("b"), node("lonely")],
            &[("a".into(), "b".into()), ("b".into(), "ghost".into())],
            el("p").text("the table"),
        )
        .render();
        let data: Value = serde_json::from_str(
            &html
                .split("data-graph=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
                .expect("the graph's data")
                .replace("&quot;", "\"")
                .replace("&amp;", "&"),
        )
        .expect("the graph's data is JSON");
        assert_eq!(data["layout"], "directed");
        let ids: Vec<&str> = data["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter_map(|n| n["id"].as_str())
            .collect();
        assert_eq!(ids, ["a", "b"], "only nodes on a known edge: {html}");
        assert_eq!(data["edges"].as_array().map(Vec::len), Some(1));
        assert!(html.contains("the table"), "the fallback stays beneath");
        let force = graph("Mesh", Layout::Force, &[], &[], el("p")).render();
        assert!(force.contains("force"), "{force}");
    }

    /// A plan status is drawn in its word's tone, and an unknown word in the neutral one.
    #[test]
    fn a_status_is_drawn_in_its_words_tone() {
        for (word, tone) in [
            ("done", "green"),
            ("ACTIVE", "blue"),
            ("verify", "blue"),
            ("ready", "cyan"),
            ("blocked", "rose"),
            ("planned", "violet"),
            ("something-new", "orange"),
        ] {
            assert_eq!(status_tone(word), tone, "{word}");
        }
    }

    /// A timeline keeps the source's order and shows each entry's day, with the full
    /// timestamp in its datetime.
    #[test]
    fn a_timeline_keeps_the_order_and_shows_the_day() {
        let html = timeline(vec![
            (
                "2026-10-11T09:00:00Z".into(),
                "second".into(),
                el("p").text("b"),
            ),
            (
                "2026-10-10T09:00:00Z".into(),
                "first".into(),
                el("p").text("a"),
            ),
        ])
        .render();
        assert!(html.find("second") < html.find("first"), "{html}");
        assert!(html.contains("datetime=\"2026-10-11T09:00:00Z\""));
        assert!(html.contains(">2026-10-11<"));
    }

    #[test]
    fn a_number_is_shown_as_the_source_gave_it_rounded_only_when_fractional() {
        let a = answer(Ok(
            serde_json::json!({ "n": 16, "r": 2.2857142857142856, "z": 0 }),
        ));
        assert_eq!(shown(&a.read("/n")), "16");
        assert_eq!(shown(&a.read("/r")), "2.29");
        assert_eq!(shown(&a.read("/z")), "0", "a measured zero is a zero");
        assert_eq!(shown(&a.read("/missing")), "none");
    }

    #[test]
    fn a_donut_draws_the_counts_it_lists_and_says_when_there_are_none() {
        let html = donut("issues", &[("ready".into(), 3), ("blocked".into(), 1)]).render();
        assert!(
            html.contains("stroke-dasharray=\"75.000 25.000\""),
            "{html}"
        );
        assert!(html.contains(">ready<") && html.contains(">3<"));
        assert!(html.contains("<strong>4</strong>"));
        assert!(donut("issues", &[("ready".into(), 0)])
            .render()
            .contains("Nothing has been counted"));
    }

    #[test]
    fn a_meter_shows_its_two_numbers_and_never_invents_a_total() {
        assert!(meter(Some(3), Some(4)).render().contains("3 of 4"));
        assert!(meter(Some(3), Some(4)).render().contains("width:75%"));
        assert_eq!(
            meter(None, Some(4)).render(),
            "<span class=\"mj-ui-meter-text\">unknown</span>"
        );
    }

    #[test]
    fn a_panel_names_its_source_and_its_technical_reference_once() {
        let a = answer(Ok(Value::Null));
        let html = panel("Plan", "sub", el("p"), &[&a]).render();
        assert!(html.contains(">plan.status<") && html.contains("5 ms"));
        // the Cockpit is the low-level reference: one link per source, and nowhere else
        assert_eq!(html.matches("/cockpit/").count(), 1, "{html}");
        assert!(html.contains("href=\"/cockpit/capabilities/plan.status\""));
        // the line is the panel's to declare and the frame's to place (I2912)
        assert!(html.contains("data-source=\"plan.status\""), "{html}");
    }

    /// A screen's sources are one disclosure at its foot: the lines leave the panels, a
    /// source two panels read from is named once, a source asked with an input is cited with
    /// it, the panels' order is kept, and a screen that cited nothing gains nothing (I2912).
    #[test]
    fn a_screens_sources_are_one_disclosure_with_each_source_once() {
        let status = answer(Ok(Value::Null));
        let mut moves = answer(Ok(Value::Null));
        moves.source = Source::with("executions.list", r#"{"capability":"plan.transition"}"#);
        let screen = el("div")
            .class("mj-ui-stack")
            .child(panel("One", "sub", el("p"), &[&status]))
            .child(panel("Two", "sub", el("p"), &[&status, &moves]));
        let html = disclose_sources(screen).render();
        assert_eq!(
            html.matches("<details class=\"mj-ui-sources\"").count(),
            1,
            "{html}"
        );
        assert_eq!(html.matches("data-source=").count(), 2, "{html}");
        assert_eq!(
            html.matches("href=\"/cockpit/capabilities/plan.status\"")
                .count(),
            1,
            "{html}"
        );
        assert!(
            html.contains(
                "data-source=\"executions.list {&quot;capability&quot;:&quot;plan.transition&quot;}\""
            ),
            "{html}"
        );
        // after the last panel, in the panels' order, and counted
        let foot = html.rfind("class=\"mj-ui-panel\"").expect("a panel");
        let first = html.find("data-source=").expect("a line");
        assert!(first > foot, "{html}");
        assert!(
            html.find("data-source=\"plan.status\"") < html.find("data-source=\"executions.list"),
            "{html}"
        );
        assert!(
            html.contains("<span data-source-count>2</span> read for this screen"),
            "{html}"
        );
        // the panels keep no footer of their own: no source line before the disclosure
        let panels = &html[..html
            .find("<details class=\"mj-ui-sources\"")
            .expect("the disclosure")];
        assert!(!panels.contains("mj-ui-source"), "{panels}");

        let bare = el("div").child(el("p").text("no panel"));
        assert_eq!(disclose_sources(bare.clone()).render(), bare.render());
    }

    #[test]
    fn an_absent_state_word_is_unknown() {
        assert_eq!(state_word(&serde_json::json!({}), "status"), "unknown");
        assert_eq!(
            state_word(&serde_json::json!({ "status": "" }), "status"),
            "unknown"
        );
        assert_eq!(
            state_word(&serde_json::json!({ "status": "warn" }), "status"),
            "warn"
        );
    }

    /// A value a source does not have reads `none`, never a blank; one it has is itself.
    #[test]
    fn a_missing_value_reads_none() {
        let e = serde_json::json!({ "title": "A", "empty": "" });
        assert_eq!(value(&e, "title"), "A");
        assert_eq!(value(&e, "empty"), "none");
        assert_eq!(value(&e, "absent"), "none");
        assert_eq!(none().render(), "<span class=\"mj-ui-dim\">none</span>");
    }

    /// A list cut short says how many it leaves out and where the whole list is; one that
    /// was not cut says nothing.
    #[test]
    fn a_cut_list_says_what_it_leaves_out() {
        assert!(more(8, 8, Some("/ui/roadmap")).is_none());
        assert!(more(3, 2, None).is_none());
        let html = more(8, 31, Some("/ui/roadmap"))
            .expect("a cut list")
            .render();
        assert!(html.contains("The first 8 of 31; 23 more"), "{html}");
        assert!(html.contains("href=\"/ui/roadmap\""), "{html}");
        let nowhere = more(10, 12, None).expect("a cut list").render();
        assert!(
            nowhere.contains("2 more") && !nowhere.contains("href"),
            "{nowhere}"
        );
    }

    /// An object leads to its technical view by its URI, percent-encoded; an id becomes a
    /// fragment that cannot break out of its attribute.
    #[test]
    fn an_object_leads_to_its_technical_view() {
        assert_eq!(
            object_href("majordomus://test/test/cases/1_a.sh"),
            "/cockpit/object?uri=majordomus%3A%2F%2Ftest%2Ftest%2Fcases%2F1_a.sh"
        );
        let html = object("majordomus://adr/adr-0135", "ADR 0135").render();
        assert!(html.contains("href=\"/cockpit/object?uri=majordomus%3A%2F%2Fadr%2Fadr-0135\""));
        assert!(
            html.contains(">ADR 0135<") && html.contains("technical view"),
            "{html}"
        );
        assert_eq!(anchor("shell-suite"), "shell-suite");
        assert_eq!(anchor("a b\"c/d@1"), "a-b-c-d-1");
        assert_eq!(
            link("/ui/docs", "Docs").render(),
            "<a class=\"mj-ui-link\" href=\"/ui/docs\">Docs</a>"
        );
        assert!(code_link("/ui/x", "x").render().contains("mj-ui-mono"));
    }

    /// Whether an object is a link is asked of the index: one it holds leads to its technical
    /// view, one it does not is its label as text, and no label at all is `none`.
    #[test]
    fn an_object_is_a_link_only_when_the_index_holds_it() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a synthetic repository");
        let ctx = repo.context().expect("a context");
        let held = object_if(&ctx, "majordomus://document/docs/DOC_0.md", "docs/DOC_0.md").render();
        assert!(held.contains("href=\"/cockpit/object?uri="), "{held}");
        let absent = object_if(&ctx, "majordomus://document/docs/NOPE.md", "docs/NOPE.md").render();
        assert_eq!(absent, "<span class=\"mj-ui-mono\">docs/NOPE.md</span>");
        assert_eq!(
            object_if(&ctx, "majordomus://document/", "").render(),
            none().render()
        );
    }

    /// An object a source names with its URI is a link, one named without is text, and one
    /// not named at all is `none`.
    #[test]
    fn an_object_is_drawn_as_its_source_names_it() {
        assert!(object_or("majordomus://rule/a@1", "a.md")
            .render()
            .contains("href="));
        assert_eq!(
            object_or("", "a.md").render(),
            "<span class=\"mj-ui-mono\">a.md</span>"
        );
        assert_eq!(
            object_or("majordomus://rule/a@1", "").render(),
            none().render()
        );
        assert_eq!(object_or("", "").render(), none().render());
    }
}
