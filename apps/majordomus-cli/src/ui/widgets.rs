//! Widgets: the declared live views, as a gallery and one by one (I5326).
//!
//! [`draw`] is the one drawing of a widget, composed from the UI's kit. The page holds it, so it
//! is complete without a script and in a published snapshot; an MCP Apps host asks for the same
//! drawing with `widgets.read`. `share/ui/widget.js`, one file for both, only keeps it current
//! and carries the calls of its forms.

use serde_json::{json, Value};

use crate::capability::Context;
use crate::cockpit::html::{el, El};
use crate::cockpit::view::word_badge;

use super::shell::View;
use super::source::{ask, Answer, Source};
use super::view::{hero, kpi_count, link, list, meter, panel, technical, text, unanswered, wide};
use crate::widgets::{ActionView, WidgetView};

/// The route of the gallery; one widget is at `<route>/<id>`.
pub const ROUTE: &str = "/ui/widgets";

/// The query parameter the dispatcher hands the id of one widget in.
pub const WIDGET: &str = "widget";

/// The route of `widgets.read`, which the script asks for a newer drawing.
const READ_PATH: &str = "/api/v1/widgets/read";

/// The query parameter that narrows one widget, so that its address is the view that is shown.
const SUBJECT: &str = "subject";

const WIDGETS: Source = Source::of("widgets.list");

/// The id a path below the gallery's names, when it is one.
pub fn address(path: &str) -> Option<String> {
    path.strip_prefix(ROUTE)?
        .strip_prefix('/')
        .filter(|id| !id.is_empty() && !id.contains('/'))
        .map(String::from)
}

/// The list of widgets. The remembered one is shown at once and may be a minute old, and a
/// widget is two files that can appear at any time: a name it does not hold is looked up again
/// before the page says that there is no such widget.
fn listed(ctx: &Context, named: Option<&String>) -> Answer {
    let mut answer = ask(ctx, WIDGETS);
    let absent = |id: &String| {
        !list(&answer, "/widgets")
            .iter()
            .any(|w| text(w, "id") == *id)
    };
    if answer.ok().is_some() && named.is_some_and(absent) {
        answer.value = ctx
            .execute(WIDGETS.capability, json!({}))
            .map(std::sync::Arc::new)
            .map_err(|e| e.to_string());
    }
    answer
}

/// The gallery, or the one widget the query names; `lib` is the script's URL.
pub fn screen(ctx: &Context, query: &[(String, String)], lib: &str) -> View {
    let asked = |name: &str| query.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let named = asked(WIDGET);
    let answer = listed(ctx, named);
    let subject = named.and(asked(SUBJECT));
    let all = list(&answer, "/widgets");
    let shown: Vec<&Value> = all
        .iter()
        .filter(|w| named.is_none_or(|id| text(w, "id") == *id))
        .collect();
    if let (Some(id), true, Some(_)) = (named, shown.is_empty(), answer.ok()) {
        return super::shell::not_found(&format!("{ROUTE}/{id}"));
    }
    let title = match (named, shown.first()) {
        (Some(_), Some(w)) => text(w, "title"),
        _ => "Widgets".to_string(),
    };
    let top = hero(
        "puzzle",
        "violet",
        &title,
        "Live views of the same state, here and in an MCP host.",
        "Each view reads capabilities that already exist. An MCP Apps host such as Claude draws the same view from the same answer, and an action taken in one is seen in the other.",
        vec![
            kpi_count("Widgets", &answer.read("/widgets")),
            kpi_count("Unreadable declarations", &answer.read("/problems")),
        ],
    );
    let mut grid = el("div").class("mj-ui-grid");
    if let Some(reason) = unanswered(&answer) {
        grid = grid.child(wide(panel("Widgets", "", reason, &[&answer])));
    }
    for w in shown {
        grid = grid.child(match named {
            Some(_) => wide(one(
                ctx,
                w,
                &answer,
                Some(subject.map_or("", String::as_str)),
            )),
            None => one(ctx, w, &answer, None),
        });
    }
    let problems = list(&answer, "/problems");
    if !problems.is_empty() {
        let lines = problems
            .iter()
            .filter_map(Value::as_str)
            .map(|p| el("li").text(p));
        grid = grid.child(wide(panel(
            "Declarations that could not be read",
            "Each names its file and what is wrong with it.",
            el("ul").class("mj-ui-prose-list").children(lines),
            &[&answer],
        )));
    }
    View::new(
        title,
        el("div")
            .class("mj-ui-stack")
            .child(top)
            .child(grid)
            .child(el("script").attr("src", lib).flag("defer")),
    )
}

/// One widget: its live view, and where everything it shows and does comes from. `own` is there
/// on the widget's own page, with the subject its address names or nothing in it.
fn one(ctx: &Context, w: &Value, answer: &Answer, own: Option<&str>) -> El {
    let id = text(w, "id");
    let mut input = json!({ "widget": id, "draw": true });
    let subject = own.filter(|s| !s.is_empty());
    if let Some(s) = subject {
        input[SUBJECT] = json!(s);
    }
    let reading = ctx.read(crate::widgets::READ, input);
    let mut mount = el("mj-widget")
        .attr("data-widget", id.clone())
        .attr("data-read", READ_PATH)
        .when(own.is_some(), |m| m.flag("data-addressed"));
    if let Some(s) = subject {
        mount = mount.attr("data-subject", s);
    }
    mount = match &reading.value {
        Ok(v) => mount
            .attr("data-revision", text(v, "revision"))
            .raw(text(v, "html")),
        Err(e) => mount.child(
            el("p")
                .class("mj-ui-empty")
                .text(format!("Not read yet: {e}")),
        ),
    };
    let origin = el("details")
        .class("mj-ui-detail")
        .child(el("summary").text("Where this comes from"))
        .child(
            el("ul").class("mj-ui-prose-list").children(
                ["sources", "actions"]
                    .iter()
                    .filter_map(|key| w.get(*key).and_then(Value::as_array))
                    .flatten()
                    .map(|entry| text(entry, "capability"))
                    .map(|name| el("li").child(link(technical(&name), name))),
            ),
        )
        .child(
            el("p")
                .class("mj-ui-line")
                .child(link(
                    format!("{READ_PATH}?widget={id}"),
                    "The same answer as JSON",
                ))
                .text(format!(" · MCP resource {}", text(w, "resource"))),
        );
    let body = el("div")
        .class("mj-ui-stack")
        .child(mount)
        .child(origin)
        .child(link(text(w, "path"), "Open on its own page"));
    panel(&text(w, "title"), &text(w, "description"), body, &[answer])
}

/// The drawing of one answer, the only one there is: the page holds it, and the script swaps
/// it in on every host. Its two parts are swapped apart, so that a form somebody is writing in
/// stays while the state above it changes.
pub(crate) fn draw(answer: &WidgetView) -> El {
    el("div")
        .class("mj-ui-stack")
        .child(
            el("p")
                .class("mj-ui-dim")
                .attr("role", "status")
                .attr("data-part", "state")
                .text("As it was when this page was read."),
        )
        .child(state_part(answer))
        .child(controls_part(answer))
}

fn state_part(WidgetView { widget, view, .. }: &WidgetView) -> El {
    let mut part = el("div")
        .class("mj-ui-stack")
        .attr("data-part", "view")
        .child(
            el("p")
                .class("mj-ui-line")
                .child(word_badge(&view.state))
                .text(" ")
                .child(el("strong").text(&view.headline)),
        );
    if let Some(p) = &view.progress {
        let count = |n: i64| u64::try_from(n).ok();
        part = part.child(
            el("p")
                .class("mj-ui-line")
                .text(format!("{}: ", p.label))
                .child(meter(count(p.done), count(p.total))),
        );
    }
    if !view.facts.is_empty() {
        part = part.child(
            el("dl")
                .class("mj-ui-facts")
                .children(view.facts.iter().map(|f| {
                    el("div")
                        .class("mj-ui-fact")
                        .child(el("dt").text(&f.label))
                        .child(el("dd").text(&f.value))
                })),
        );
    }
    for (at, s) in view.sections.iter().enumerate() {
        let body = if s.items.is_empty() {
            el("p").class("mj-ui-empty").text(&s.empty)
        } else {
            el("ul")
                .class("mj-ui-prose-list")
                .children(s.items.iter().map(|i| {
                    el("li")
                        .text(format!("{} ", i.title))
                        .when(!i.state.is_empty(), |li| li.child(word_badge(&i.state)))
                        .when(!i.detail.is_empty(), |li| {
                            li.child(el("div").class("mj-ui-dim").text(&i.detail))
                        })
                }))
        };
        part = part.child(
            el("details")
                .class("mj-ui-detail")
                .attr("data-section", at.to_string())
                .when(at == 0, |d| d.flag("open"))
                .child(el("summary").text(format!("{} ({})", s.title, s.items.len())))
                .child(body),
        );
    }
    part.children(widget.sources.iter().filter_map(|s| {
        s.error.as_ref().map(|e| {
            el("p")
                .class("mj-ui-empty")
                .text(format!("Not read: {} ({e})", s.capability))
        })
    }))
}

/// What the reader can do: narrow the widget to a subject, and call its actions.
fn controls_part(WidgetView { widget, view, .. }: &WidgetView) -> El {
    let subject = view.subject.as_deref().unwrap_or_default();
    let mut part = el("div")
        .class("mj-ui-stack")
        .attr("data-part", "controls")
        .attr("data-subject", subject);
    if view.choices.len() > 1 {
        part = part.child(
            el("label")
                .class("mj-field")
                .child(
                    el("span")
                        .class("mj-field-label")
                        .text(widget.subject.as_deref().unwrap_or("Show")),
                )
                .child(
                    el("select")
                        .class("mj-select")
                        .attr("data-subjects", "")
                        .children(view.choices.iter().map(|c| {
                            el("option")
                                .attr("value", &c.id)
                                .when(c.id == subject, |o| o.flag("selected"))
                                .text(&c.title)
                        })),
                ),
        );
    }
    // an action about a subject has nothing to say when there is none
    if widget.subject.is_some() && subject.is_empty() {
        return part;
    }
    part.children(widget.actions.iter().map(form))
}

/// One action as a form. The call it makes travels with it as data, and the script makes it:
/// the capability's own route or tool, with its own validation and its own refusal.
fn form(action: &ActionView) -> El {
    let call = json!({
        "tool": action.tool, "path": action.path, "input": action.input,
        "identity": action.identity, "retry_key": action.retry_key,
    });
    el("form")
        .class("mj-ui-stack")
        .attr("data-action", &action.id)
        .attr("data-call", call.to_string())
        .children(action.fields.iter().map(|f| {
            el("label")
                .class("mj-field")
                .child(el("span").class("mj-field-label").text(&f.label))
                .child(
                    el("input")
                        .class("mj-input")
                        .attr("name", &f.name)
                        .attr("maxlength", f.max_length.to_string())
                        .attr("autocomplete", "off")
                        .flag("required"),
                )
        }))
        .child(
            // enabled by the script, which is what carries the call
            el("button")
                .class("mj-btn mj-btn--primary")
                .attr("type", "submit")
                .flag("disabled")
                .text(&action.title),
        )
        .child(
            el("p")
                .class("mj-ui-dim")
                .attr("role", "status")
                .attr("data-said", ""),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{
        Choice, Fact, Item, Progress, Projection, Section, SourceView, WidgetSummary,
    };

    #[test]
    fn a_widget_has_an_address_below_the_gallery_and_nothing_else_does() {
        assert_eq!(
            address("/ui/widgets/mesh.status").as_deref(),
            Some("mesh.status")
        );
        for other in [
            "/ui/widgets",
            "/ui/widgets/",
            "/ui/widgets/a/b",
            "/ui/widgetsx",
            "/ui",
        ] {
            assert_eq!(address(other), None, "{other}");
        }
    }

    fn answer(subject: Option<&str>) -> WidgetView {
        let choice = |id: &str| Choice {
            id: id.into(),
            title: format!("Title {id}"),
        };
        WidgetView {
            widget: WidgetSummary {
                id: "w".into(),
                title: "W".into(),
                description: "D".into(),
                icon: "list".into(),
                subject: Some("Intent".into()),
                sources: vec![SourceView {
                    name: "s".into(),
                    capability: "plan.status".into(),
                    path: None,
                    error: Some("down".into()),
                }],
                actions: vec![ActionView {
                    id: "observe".into(),
                    title: "Record".into(),
                    capability: "mesh.record.write".into(),
                    effect: crate::capability::Effect::ProcessState,
                    tool: Some("t".into()),
                    path: Some("/p".into()),
                    input: [("kind".to_string(), json!("observation"))].into(),
                    fields: vec![crate::widgets::Field {
                        name: "title".into(),
                        label: "What?".into(),
                        max_length: 200,
                    }],
                    identity: Some("session".into()),
                    retry_key: None,
                }],
                path: "/ui/widgets/w".into(),
                resource: "ui://x".into(),
            },
            view: Projection {
                headline: "<script>alert(1)</script>".into(),
                state: "blocked".into(),
                subject: subject.map(String::from),
                choices: vec![choice("a"), choice("b")],
                progress: Some(Progress {
                    label: "Met".into(),
                    done: 1,
                    total: 4,
                }),
                facts: vec![Fact {
                    label: "Stage".into(),
                    value: "planned".into(),
                }],
                sections: vec![
                    Section {
                        title: "First".into(),
                        empty: "none".into(),
                        items: vec![Item {
                            title: "one".into(),
                            detail: "more".into(),
                            state: "open".into(),
                        }],
                    },
                    Section {
                        title: "Second".into(),
                        empty: "Nothing here.".into(),
                        items: vec![],
                    },
                ],
            },
            revision: "r".into(),
            text: String::new(),
            html: None,
        }
    }

    #[test]
    fn a_drawing_holds_every_part_and_no_markup_from_an_answer() {
        let html = draw(&answer(Some("b"))).render();
        assert!(
            !html.contains("<script"),
            "an answer's text is text: {html}"
        );
        for held in [
            "&lt;script&gt;",
            "mj-badge--blocked",
            "1 of 4",
            "<dt>Stage</dt><dd>planned</dd>",
            "First (1)",
            "more",
            "Nothing here.",
            "Not read: plan.status (down)",
            "value=\"b\" selected",
            "data-action=\"observe\"",
            "maxlength=\"200\"",
        ] {
            assert!(html.contains(held), "{held} is missing from {html}");
        }
        assert_eq!(
            html.matches(" open").count(),
            1,
            "the first list is open: {html}"
        );
    }

    #[test]
    fn an_action_about_a_subject_is_not_offered_without_one() {
        assert!(!draw(&answer(None)).render().contains("<form"));
    }
}
