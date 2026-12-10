//! `/cockpit/proceed`: where a plan that proceeds stands, the page a person keeps open beside
//! a loop of `/proceed` steps.
//!
//! Everything on it is what `proceed.report` answered: the header, the selection with its
//! reason, evidence, scope and what it waits on, every milestone with DONE over its
//! non-cancelled issues, the issues of the milestone in focus with their delivery stage, and
//! every source read or unread. Beside them, the same report drawn as the terminal draws it,
//! at the size the URL asks (`?width=&height=`, 80 by 24 when absent), so a size is a link a
//! person can share. The page decides nothing of its own.

use serde_json::json;

use crate::capability::builtin::proceed::report::ProceedReport;
use crate::capability::builtin::proceed::ProceedSourceState as SourceState;
use crate::capability::Context;
use crate::http::router::percent_encode;

use super::html::{el, text, El, Node};
use super::nav::Area;
use super::pages::{ask, failed, param, select, word, Page};
use super::view::{
    alert, card, card_with, cell, facts, link, mono, nothing, pre, row, statistic, table, tag,
    text_cell, word_badge,
};

/// The sizes offered as one click: a classic terminal, a laptop's, a wide one, and the owner's.
const PRESETS: &[(u32, u32)] = &[(80, 24), (120, 40), (160, 50), (238, 59)];

/// What a page about a report is titled.
const TITLE: &str = "Proceed report";

/// Where a size and a milestone are shown.
fn href(width: u32, height: u32, milestone: Option<&str>) -> String {
    let mut h = format!("/cockpit/proceed?width={width}&height={height}");
    if let Some(m) = milestone {
        h.push_str(&format!("&milestone={}", percent_encode(m)));
    }
    h
}

/// A dimension the URL asks for: a whole number from 1, or the reason it is not one.
fn dimension(query: &[(String, String)], key: &str) -> Result<Option<u32>, String> {
    match param(query, key) {
        None => Ok(None),
        Some(v) => match v.parse::<u32>() {
            Ok(n) if n > 0 => Ok(Some(n)),
            _ => Err(format!(
                "`{key}` is a whole number from 1, and `{v}` is not one"
            )),
        },
    }
}

/// The page.
pub fn page(ctx: &Context, query: &[(String, String)]) -> Page {
    let (width, height) = match (dimension(query, "width"), dimension(query, "height")) {
        (Ok(w), Ok(h)) => (w, h),
        (Err(e), _) | (_, Err(e)) => return failed(Area::Plan, TITLE, e).status(400),
    };
    let milestone = param(query, "milestone");
    let mut input = json!({});
    for (key, value) in [("width", width), ("height", height)] {
        if let Some(v) = value {
            input[key] = json!(v);
        }
    }
    if let Some(m) = &milestone {
        input["milestone"] = json!(m);
    }
    let report: ProceedReport = match ask(ctx, "proceed.report", input) {
        Ok(r) => r,
        Err(e) => return failed(Area::Plan, TITLE, e),
    };
    Page::new(Area::Plan, TITLE, body(&report, milestone.as_deref()))
        .subtitle(format!(
            "{} · {} · the plan, the selection and every source, read live",
            report.header.repository, report.header.at
        ))
        .trail(vec![("Plan", Some("/cockpit/plan")), (TITLE, None)])
}

/// The page's body, from the report alone.
fn body(r: &ProceedReport, milestone: Option<&str>) -> El {
    let source = "proceed.report";
    let done: u32 = r.milestones.iter().map(|m| m.done).sum();
    let total: u32 = r.milestones.iter().map(|m| m.total).sum();
    let statistics = el("div")
        .class("mj-stats")
        .child(statistic(
            r.selection
                .issue
                .clone()
                .unwrap_or_else(|| "nothing".into()),
            "selected",
            source,
        ))
        .child(statistic(r.focus.clone(), "milestone in focus", source))
        .child(statistic(format!("{done}/{total}"), "issues done", source))
        .child(statistic(
            match r.header.production.behind {
                Some(n) => n.to_string(),
                None => "unknown".into(),
            },
            "commits production lacks",
            source,
        ));
    el("div")
        .child(el("p").class("mj-lede").text(
            "What a person watching a loop of /proceed steps reads: the decision proceed.plan \
             answers and why, how far every milestone has come, where each issue of the \
             milestone in focus has travelled, and which sources were read. A source that \
             could not be read says so; it is never shown as empty. The same model is \
             `majordomus proceed report` in a terminal, GET /api/v1/proceed/report and the \
             MCP tool majordomus_proceed_report.",
        ))
        .child(statistics)
        .child(header_card(r))
        .child(selection_card(r))
        .child(milestones_card(r, milestone))
        .child(issues_card(r))
        .child(sources_card(r))
        .child(terminal_card(r, milestone))
}

/// The repository, the trunk, this checkout and production.
fn header_card(r: &ProceedReport) -> El {
    let h = &r.header;
    let or_unknown = |v: &Option<String>| v.clone().unwrap_or_else(|| "unknown".into());
    let p = &h.production;
    let production = el("span")
        .child(word_badge(&word(&p.state)))
        .text(" ")
        .text(match (&p.deployment, &p.commit) {
            (Some(d), Some(c)) => format!("{d} serves {}", short(c)),
            _ => String::new(),
        })
        .text(match p.behind {
            Some(0) => " · the trunk's commit".to_string(),
            Some(n) => format!(" · {n} commit(s) behind the trunk"),
            None => String::new(),
        })
        .child(el("div").class("mj-note").text(p.detail.clone()));
    card(
        "Where the work stands",
        facts(vec![
            ("Repository", text(h.repository.clone())),
            ("Read at", Node::Element(mono(h.at.clone()))),
            (
                "Trunk",
                Node::Element(mono(format!(
                    "{} {}",
                    or_unknown(&h.trunk),
                    h.trunk_commit.as_deref().map(short).unwrap_or("")
                ))),
            ),
            (
                "This checkout",
                Node::Element(mono(format!(
                    "{} {}",
                    or_unknown(&h.branch),
                    h.head.as_deref().map(short).unwrap_or("")
                ))),
            ),
            ("Production", Node::Element(production)),
        ]),
    )
}

/// The decision: what is selected and why, and what it waits on.
fn selection_card(r: &ProceedReport) -> El {
    let s = &r.selection;
    let aside = link("/cockpit/capabilities/proceed.plan", "proceed.plan");
    let list = |items: &[String]| -> Node {
        if items.is_empty() {
            return text("none");
        }
        Node::Element(
            el("ol")
                .class("mj-list")
                .children(items.iter().map(|i| el("li").child(mono(i.clone())))),
        )
    };
    let mut rows = vec![];
    if let Some(issue) = &s.issue {
        rows.push((
            "Selected",
            Node::Element(
                el("span")
                    .child(
                        el("a")
                            .class("mj-link mj-mono")
                            .attr(
                                "href",
                                format!("/cockpit/plan/issues/{}", percent_encode(issue)),
                            )
                            .text(issue.clone()),
                    )
                    .text(format!(" {}", s.title.clone().unwrap_or_default()))
                    .when(s.provisional, |e| e.text(" ").child(tag("provisional"))),
            ),
        ));
        rows.push(("Finishes with", text(s.objective.clone())));
        rows.push((
            "Evidence",
            text(format!("{} of {}", s.evidence_have, s.evidence_need)),
        ));
        rows.push(("Scope", list(&s.scope)));
    }
    rows.push(("Why", text(s.reason.clone())));
    rows.push(("Waits on", list(&s.waits_on)));
    if !s.next.is_empty() {
        rows.push(("Next", list(&s.next)));
    }
    card_with("The selection", aside, facts(rows))
}

/// A milestone's DONE over its non-cancelled issues, as the Cockpit's progress bar.
fn progress(done: u32, total: u32) -> El {
    let percent = (done * 100).checked_div(total).unwrap_or(0);
    el("div")
        .class("mj-progress")
        .attr("role", "progressbar")
        .attr("aria-valuenow", percent.to_string())
        .attr("aria-valuemin", "0")
        .attr("aria-valuemax", "100")
        .attr("aria-label", format!("{done} of {total} issues done"))
        .child(
            el("div")
                .class("mj-progress-bar")
                .attr("style", format!("width:{percent}%")),
        )
        .child(
            el("span")
                .class("mj-progress-text")
                .text(format!("{done}/{total}")),
        )
}

/// Every milestone, in the plan's order, the one in focus marked.
fn milestones_card(r: &ProceedReport, milestone: Option<&str>) -> El {
    let rows: Vec<El> = r
        .milestones
        .iter()
        .map(|m| {
            let width = r.canvas.width;
            let height = r.canvas.height;
            row(vec![
                cell(word_badge(&m.status)),
                cell(
                    el("a")
                        .class("mj-link mj-mono")
                        .attr("href", href(width, height, Some(&m.id)))
                        .attr("title", "focus the report on this milestone")
                        .text(m.id.clone())
                        .when(m.focus, |e| e.attr("aria-current", "true")),
                )
                .when(m.focus, |c| {
                    c.child(el("span").text(" ")).child(tag("focus"))
                }),
                text_cell(m.title.clone()),
                cell(progress(m.done, m.total)),
            ])
        })
        .collect();
    card_with(
        "Milestones",
        el("span")
            .child(link("/cockpit/plan", "the plan"))
            .when(milestone.is_some(), |e| {
                e.text(" · ").child(link(
                    href(r.canvas.width, r.canvas.height, None),
                    "the active milestone",
                ))
            }),
        if rows.is_empty() {
            nothing("The plan declares no milestone.")
        } else {
            table(&["Status", "Milestone", "Title", "Done"], rows)
        },
    )
}

/// The issues of the milestone in focus, with their status and delivery stage.
fn issues_card(r: &ProceedReport) -> El {
    let rows: Vec<El> = r
        .issues
        .iter()
        .map(|i| {
            row(vec![
                cell(
                    el("a")
                        .class("mj-link mj-mono")
                        .attr(
                            "href",
                            format!("/cockpit/plan/issues/{}", percent_encode(&i.id)),
                        )
                        .text(i.id.clone()),
                )
                .when(i.selected, |c| {
                    c.child(el("span").text(" ")).child(tag("selected"))
                }),
                cell(word_badge(&i.status)),
                cell(match &i.stage {
                    Some(stage) => mono(stage.clone()),
                    None => el("span").class("mj-muted").text("unread"),
                }),
                text_cell(i.title.clone()),
            ])
        })
        .collect();
    card_with(
        format!("Issues of {}", r.focus),
        el("span")
            .class("mj-note")
            .text(format!("stages: {}", r.stages.join(" → "))),
        if rows.is_empty() {
            nothing("This milestone declares no issue.")
        } else {
            table(&["Issue", "Status", "Delivery", "Title"], rows)
        },
    )
}

/// Every source the report was read from, read or not.
fn sources_card(r: &ProceedReport) -> El {
    let rows: Vec<El> = r
        .sources
        .iter()
        .map(|s| {
            row(vec![
                cell(mono(s.source.clone())),
                cell(word_badge(&word(&s.state))),
                text_cell(s.holds.to_string()),
                text_cell(s.summary.clone()),
            ])
        })
        .collect();
    card(
        "Sources",
        el("div")
            .when(
                r.sources.iter().any(|s| s.state != SourceState::Read),
                |e| {
                    e.child(alert(
                        "warn",
                        "A source below was not read in full. What it would have said is not \
                         known, and the report does not count it as nothing.",
                    ))
                },
            )
            .child(table(&["Source", "State", "Holds", "What was read"], rows)),
    )
}

/// The report as the terminal draws it, at the size the URL asks, with the sizes offered.
fn terminal_card(r: &ProceedReport, milestone: Option<&str>) -> El {
    let (w, h) = (r.canvas.width, r.canvas.height);
    let presets = el("div")
        .class("mj-marks")
        .children(PRESETS.iter().map(|(pw, ph)| {
            el("a")
                .class("mj-link mj-mono")
                .attr("href", href(*pw, *ph, milestone))
                .when((*pw, *ph) == (w, h), |e| e.attr("aria-current", "true"))
                .text(format!("{pw}×{ph}"))
        }));
    let number = |name: &str, label: &str, value: u32| {
        el("label")
            .class("mj-field")
            .child(el("span").class("mj-field-label").text(label))
            .child(
                el("input")
                    .class("mj-input")
                    .attr("type", "number")
                    .attr("min", "1")
                    .attr("name", name)
                    .attr("value", value.to_string()),
            )
    };
    let form = el("form")
        .class("mj-filters")
        .attr("method", "get")
        .attr("action", "/cockpit/proceed")
        .child(number("width", "Columns", w))
        .child(number("height", "Rows", h))
        .child(select(
            "milestone",
            "Milestone",
            milestone,
            r.milestones
                .iter()
                .map(|m| (m.id.clone(), format!("{} — {}", m.id, m.title)))
                .collect(),
        ))
        .child(
            el("button")
                .class("mj-button")
                .attr("type", "submit")
                .text("Draw"),
        );
    card_with(
        format!("As the terminal draws it, {w}×{h}"),
        presets,
        el("div")
            .child(el("p").class("mj-note").text(
                "Every column is allotted from the width, so no line is wider and the report is \
                 never taller; from 140 columns the milestones and the issues sit side by side. \
                 In a terminal the size is measured (--width and --height, then COLUMNS and \
                 LINES, then the device), colour follows the terminal and NO_COLOR, and --watch \
                 redraws it in place until Ctrl-C.",
            ))
            .child(form)
            .child(pre(r.text.clone())),
    )
}

/// A commit, as wide as a person reads one.
fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(page: &Page) -> String {
        page.main.render()
    }

    #[test]
    fn the_page_shows_the_report_and_draws_it_at_the_size_asked() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let q = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let p = page(&ctx, &q(&[("width", "100"), ("height", "30")]));
        assert_eq!(p.status, 200);
        let body = html(&p);
        for want in [
            "The selection",
            "Milestones",
            "Sources",
            "As the terminal draws it, 100×30",
            "proceed report",
            "href=\"/cockpit/proceed?width=238&amp;height=59\"",
        ] {
            assert!(body.contains(want), "missing {want:?}");
        }
        assert!(
            page(&ctx, &[]).status == 200,
            "80 by 24 when no size is asked"
        );
        assert_eq!(page(&ctx, &q(&[("width", "0")])).status, 400);
        assert_eq!(page(&ctx, &q(&[("height", "tall")])).status, 400);
        assert_eq!(page(&ctx, &q(&[("milestone", "M999")])).status, 500);
    }

    #[test]
    fn the_specimen_shows_a_selection_production_and_a_focused_milestone() {
        let mut r = crate::capability::builtin::proceed::report::specimen_report();
        r.selection.provisional = true;
        let focus = r.focus.clone();
        let body = body(&r, Some(&focus)).render();
        for want in [
            "provisional",
            "commit(s) behind the trunk",
            "aria-current=\"true\"",
            "selected",
            "the active milestone",
            "role=\"progressbar\"",
        ] {
            assert!(body.contains(want), "missing {want:?}");
        }
        assert_eq!(
            href(80, 24, Some("a b")),
            "/cockpit/proceed?width=80&height=24&milestone=a%20b"
        );
        assert!(progress(0, 0).render().contains("width:0%"));
        assert_eq!(short("0123456789abcdef"), "0123456789ab");
        let mut empty = r.clone();
        empty.milestones.clear();
        empty.issues.clear();
        empty.selection = Default::default();
        empty.header.production.behind = None;
        let body = super::body(&empty, None).render();
        assert!(body.contains("declares no milestone") && body.contains("declares no issue"));
        assert!(body.contains("nothing"));
    }
}
