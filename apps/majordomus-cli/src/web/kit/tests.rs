//! What each component promises to the pages that use it.

use super::nav::page_numbers;
use super::*;
use crate::cockpit::html::{el, text};

#[test]
fn a_status_word_cannot_build_a_class_it_is_not() {
    assert_eq!(css_word("fail"), "fail");
    assert_eq!(css_word("not ok"), "not-ok");
    assert_eq!(css_word("\" onload=x"), "--onload-x");
    assert_eq!(css_word(""), "unknown");
}

#[test]
fn a_badge_shows_the_word_and_not_only_the_colour() {
    let rendered = badge("fail", "fail").render();
    assert!(rendered.contains("mj-badge--fail"), "{rendered}");
    assert!(rendered.contains(">fail<"), "{rendered}");
}

#[test]
fn a_window_is_clamped_to_the_pages_that_exist() {
    // page 0 and page 900 of a three-page listing are both a page there is
    assert_eq!(Window::new(0, 50, 120).page, 1);
    assert_eq!(Window::new(900, 50, 120).page, 3);
    assert_eq!(Window::new(2, 50, 120).range(), 50..100);
    // the last page is short, and its range stops at what there is
    assert_eq!(Window::new(3, 50, 120).range(), 100..120);
    // an empty listing still has a page, and slicing it takes nothing
    let empty = Window::new(1, 50, 0);
    assert_eq!(empty.pages(), 1);
    assert_eq!(empty.range(), 0..0);
}

#[test]
fn a_thousand_pages_do_not_render_a_thousand_links() {
    // the first, the last, the neighbours, and a gap for what is skipped
    assert_eq!(
        page_numbers(7, 19),
        vec![Some(1), None, Some(6), Some(7), Some(8), None, Some(19)]
    );
    // no gap marker where nothing is skipped
    assert_eq!(page_numbers(2, 3), vec![Some(1), Some(2), Some(3)]);
    assert_eq!(page_numbers(1, 1), vec![Some(1)]);
}

#[test]
fn a_listing_of_one_page_offers_no_page_links() {
    let rendered = pagination(Window::new(1, 50, 12), |n| format!("?page={n}")).render();
    assert!(rendered.contains("1–12 of 12"), "{rendered}");
    assert!(!rendered.contains("mj-page-link"), "{rendered}");
}

#[test]
fn a_page_head_shows_what_it_was_given_and_nothing_it_was_not() {
    let bare = page_head(PageHead {
        title: "Plan".into(),
        ..Default::default()
    })
    .render();
    assert_eq!(
        bare,
        "<header class=\"mj-page-head\"><div class=\"mj-page-text\"><h1 class=\"mj-page-title\">Plan</h1></div></header>"
    );
    let full = page_head(PageHead {
        id: Some("t"),
        glyph: Some(("list".into(), "cyan".into())),
        eyebrow: Some("Issue".into()),
        title: "I1".into(),
        sub: Some("one line".into()),
        lead: Some("one sentence".into()),
        actions: vec![el("a").attr("href", "/x").text("Go")],
    })
    .render();
    for want in [
        "mj-page-glyph mj-tone--cyan",
        "<p class=\"mj-page-eyebrow\">Issue</p>",
        "<h1 class=\"mj-page-title\" id=\"t\">I1</h1>",
        "<p class=\"mj-page-subtitle\">one line</p>",
        "<p class=\"mj-page-lead\">one sentence</p>",
        "<div class=\"mj-page-actions\"><a href=\"/x\">Go</a></div>",
    ] {
        assert!(full.contains(want), "no {want}: {full}");
    }
}

#[test]
fn a_panel_carries_its_head_its_aside_and_its_body() {
    let html = panel(
        Panel::new("Issues", el("p").text("body"))
            .sub("every one")
            .label("All issues")
            .aside(Some(more("/ui/issues", "View all", "Issues"))),
    )
    .render();
    assert!(html.starts_with("<section class=\"mj-panel\" aria-label=\"All issues\">"));
    assert!(html.contains(
        "<h2 class=\"mj-panel-title\">Issues</h2><p class=\"mj-panel-sub\">every one</p>"
    ));
    assert!(html.contains("aria-label=\"View all: Issues\""));
    assert!(html.contains("<div class=\"mj-panel-body\"><p>body</p></div>"));
    let plain = panel(Panel::new("Issues", el("p"))).render();
    assert!(
        !plain.contains("aria-label") && !plain.contains("mj-panel-sub"),
        "{plain}"
    );
}

/// Without a script the link is the way to a slow panel, so it leads where the script reads.
#[test]
fn a_deferred_panel_is_a_link_to_its_own_page() {
    let html = deferred(
        "Queue",
        "asked on its own",
        "/ui/panels/queue",
        "Open the queue",
    )
    .render();
    assert!(html.contains("data-panel-src=\"/ui/panels/queue\""));
    assert!(html.contains("aria-busy=\"false\""));
    assert!(html.contains("<a class=\"mj-link\" href=\"/ui/panels/queue\">Open the queue</a>"));
}

#[test]
fn the_grid_the_wide_panel_and_the_stack_hold_what_they_are_given() {
    let html = grid(vec![wide(el("i")), stack(vec![el("b"), el("u")])]).render();
    assert_eq!(
        html,
        "<div class=\"mj-panels\"><div class=\"mj-span\"><i></i></div><div class=\"mj-blocks\"><b></b><u></u></div></div>"
    );
}

#[test]
fn a_tile_says_what_it_measures_its_value_and_its_source() {
    let html = kpis(
        Some("at a glance"),
        vec![
            kpi(Tile::new("Ready", "429", "plan.status").title("read from plan.status")),
            kpi_link(
                kpi(Tile::new("Mesh", "", "mesh.peers").words("not observed")),
                "/ui/mesh",
            ),
            kpi(Tile::new("Health", "", "health.report").badge(badge("warn", "warn"))),
            kpi(Tile::new("Done", "", "plan.status").value("520")),
        ],
    )
    .expect("four tiles are a group")
    .render();
    assert_eq!(html.matches("<li class=\"mj-kpi\">").count(), 4);
    assert!(html.contains("<span class=\"mj-kpi-body\" title=\"read from plan.status\"><span class=\"mj-kpi-label\">Ready</span><span class=\"mj-kpi-value\">429</span><span class=\"mj-kpi-source\">plan.status</span></span>"), "{html}");
    assert!(html.contains("<a class=\"mj-kpi-link\" href=\"/ui/mesh\">"));
    assert!(html.contains("mj-kpi-value--words\">not observed<"));
    assert!(html.contains("<span class=\"mj-kpi-value\"><span class=\"mj-badge mj-badge--warn\">"));
    assert!(html.contains(">520<"));
}

/// An empty frame reads as values that failed to load (the pull-request screen drew one).
#[test]
fn no_tile_is_no_group() {
    assert!(kpis(None, Vec::new()).is_none());
}

#[test]
fn names_stand_beside_their_values() {
    let list = facts(vec![("branch", text("master"))]).render();
    assert_eq!(
        list,
        "<dl class=\"mj-facts\"><dt class=\"mj-facts-key\">branch</dt><dd class=\"mj-facts-value\">master</dd></dl>"
    );
    let tiles = fact_tiles([fact("Next merge", el("b").text("#1"))]).render();
    assert_eq!(
        tiles,
        "<dl class=\"mj-fact-tiles\"><div class=\"mj-fact\"><dt>Next merge</dt><dd><b>#1</b></dd></div></dl>"
    );
}

#[test]
fn a_table_scrolls_inside_itself_and_a_keyboard_reaches_it() {
    let html = table(&["Issue"], vec![el("tr").child(el("td").text("I1"))]).render();
    assert!(
        html.starts_with("<div class=\"mj-table-wrap\" tabindex=\"0\"><table class=\"mj-table\">")
    );
    assert!(html.contains("<th scope=\"col\">Issue</th>"));
}

#[test]
fn a_meter_draws_a_share_and_never_invents_one() {
    let html = meter(Some(3), Some(7)).render();
    assert!(
        html.contains("width=\"42\"") && html.contains(">3 of 7<"),
        "{html}"
    );
    assert!(
        !html.contains("style="),
        "a width is an attribute, never a style"
    );
    assert!(meter(Some(9), Some(7)).render().contains("width=\"100\""));
    let none = meter(Some(0), Some(0)).render();
    assert!(none.contains("0 of 0") && !none.contains("<svg"), "{none}");
    assert!(meter(None, Some(7)).render().contains("unknown"));
}

#[test]
fn a_timeline_keeps_the_order_and_both_forms_of_the_time() {
    let at = |t: &str, title: &str| Moment {
        at: t.into(),
        shown: t[..10].into(),
        title: title.into(),
        detail: el("span").text("detail"),
    };
    let html = timeline(vec![
        at("2026-12-25T10:00:00Z", "new"),
        at("2026-12-24T10:00:00Z", "old"),
    ])
    .render();
    assert!(html.find(">new<") < html.find(">old<"));
    assert!(
        html.contains("datetime=\"2026-12-25T10:00:00Z\">2026-12-25</time>"),
        "{html}"
    );
}

#[test]
fn a_word_nobody_filed_wears_no_meaning() {
    assert!(word_badge("fail").render().contains("mj-badge--fail"));
    assert_eq!(
        word_badge("a word of nobody").render(),
        "<span class=\"mj-tag\">a word of nobody</span>"
    );
}

#[test]
fn only_a_failure_interrupts() {
    assert!(alert("fail", "broken").render().contains("role=\"alert\""));
    assert!(alert("warn", "careful")
        .render()
        .contains("role=\"status\""));
    assert_eq!(
        empty("nothing").render(),
        "<p class=\"mj-empty\">nothing</p>"
    );
}

#[test]
fn the_filter_bar_is_an_address_that_keeps_what_was_picked() {
    let bar = |clear| {
        filters(
            "/ui/issues",
            vec![
                search("q", "Search issues", "Id or title", "a \"quoted\" word"),
                select(
                    "milestone",
                    "Milestone",
                    vec![
                        Choice {
                            value: "M1".into(),
                            label: "first".into(),
                        },
                        Choice {
                            value: "M2".into(),
                            label: "second".into(),
                        },
                    ],
                    Some("M2"),
                ),
            ],
            vec![("status", "READY".into())],
            clear,
        )
        .render()
    };
    let html = bar(Some("/ui/issues"));
    assert!(html.contains("method=\"get\"") && html.contains("action=\"/ui/issues\""));
    assert!(
        html.contains("<input type=\"hidden\" name=\"status\" value=\"READY\">"),
        "{html}"
    );
    assert!(
        html.contains("selected=\"selected\" value=\"M2\""),
        "{html}"
    );
    assert!(!html.contains("selected=\"selected\" value=\"M1\""));
    assert!(html.contains("&quot;quoted&quot;"), "{html}");
    assert!(html.contains(">Clear</a>"));
    assert!(
        !bar(None).contains(">Clear</a>"),
        "nothing to clear while nothing is picked"
    );
}

#[test]
fn a_tab_says_how_many_are_behind_it_and_which_one_is_in_force() {
    let html = tabs(
        "Which issues",
        vec![
            Tab {
                label: "All".into(),
                count: Some(3),
                href: "/a".into(),
                current: true,
            },
            Tab {
                label: "Other".into(),
                count: None,
                href: "/b".into(),
                current: false,
            },
        ],
    )
    .render();
    assert!(
        html.contains("aria-current=\"page\">All<span class=\"mj-tabbar-count\">3</span></a>"),
        "{html}"
    );
    assert!(html.contains("href=\"/b\">Other</a>"), "{html}");
}

#[test]
fn a_trail_links_everything_but_the_page_itself() {
    assert!(breadcrumbs(&[]).render().contains("mj-hidden"));
    let html = breadcrumbs(&[
        ("Cockpit".into(), Some("/cockpit".into())),
        ("Plan".into(), None),
    ])
    .render();
    assert!(html.contains("<a href=\"/cockpit\">Cockpit</a>"));
    assert!(html.contains("<span aria-current=\"page\">Plan</span>"));
}

#[test]
fn the_ends_of_a_listing_offer_no_step_beyond_them() {
    let at = |page| pagination(Window::new(page, 50, 500), |n| format!("?page={n}")).render();
    let first = at(1);
    assert!(first.contains("mj-page-link--disabled\" aria-disabled=\"true\">Previous"));
    assert!(
        first.contains("href=\"?page=2\" rel=\"next\">Next"),
        "{first}"
    );
    assert!(first.contains("mj-page-gap"));
    let last = at(10);
    assert!(
        last.contains("rel=\"prev\"") && last.contains("aria-disabled=\"true\">Next"),
        "{last}"
    );
    assert!(pagination(Window::new(1, 50, 0), |_| String::new())
        .render()
        .contains("mj-hidden"));
}

/// The markup without the white space a template leaves between its tags.
fn tight(html: &str) -> String {
    let mut out = String::new();
    for line in html.lines() {
        out.push_str(line.trim());
    }
    out
}

/// The site's templates are held to the same file by the case
/// `one_markup_contract_across_the_two_renderers`, so neither renderer can move alone.
#[test]
fn every_shared_component_is_drawn_as_the_contract_writes_it() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test/fixtures/kit-contract.html"
    );
    let contract =
        std::fs::read_to_string(path).expect("the contract is a file of this repository");
    let drawn = [
        (
            "page_head",
            page_head(PageHead {
                eyebrow: Some("Issue".into()),
                title: "One kit".into(),
                sub: Some("one line".into()),
                lead: Some("one sentence".into()),
                ..Default::default()
            }),
        ),
        (
            "panel",
            panel(Panel::new("Issues", el("p").text("body")).sub("every one")),
        ),
        (
            "kpis",
            kpis(None, vec![kpi(Tile::new("Ready", "429", "plan.status"))]).expect("one tile"),
        ),
        ("facts", facts(vec![("branch", text("master"))])),
        ("alert", alert("fail", "broken")),
        ("badge", badge("ok", "ready")),
        (
            "table",
            table(&["Issue"], vec![el("tr").child(el("td").text("I1"))]),
        ),
        ("meter", meter(Some(3), Some(7))),
        (
            "timeline",
            timeline(vec![Moment {
                at: "2026-12-25T10:00:00Z".into(),
                shown: "2026-12-25".into(),
                title: "new".into(),
                detail: el("span").text("detail"),
            }]),
        ),
        (
            "breadcrumbs",
            breadcrumbs(&[("Home".into(), Some("/ui".into())), ("Plan".into(), None)]),
        ),
        (
            "pagination",
            pagination(Window::new(1, 50, 101), |n| format!("?page={n}")),
        ),
    ];
    let mut sections = contract.split("<!-- ").skip(1).map(|s| {
        let (name, html) = s.split_once(" -->").expect("a section is named");
        (name, tight(html))
    });
    for (name, html) in drawn {
        assert_eq!(sections.next(), Some((name, html.render())));
    }
    assert_eq!(
        sections.next(),
        None,
        "the contract names a component this test does not draw"
    );
}

#[test]
fn a_log_keeps_its_lines_in_order_as_text() {
    let line = |text: &str| Line {
        at: "t".into(),
        stream: "stderr".into(),
        text: text.into(),
    };
    let rendered = log(vec![line("one"), line("<b>two")]).render();
    assert!(
        rendered.find("one") < rendered.find("&lt;b&gt;two"),
        "{rendered}"
    );
    assert!(rendered.contains("tabindex=\"0\""), "{rendered}");
    assert!(log(vec![]).render().contains("wrote nothing"));
}

#[test]
fn a_tag_is_its_word_and_claims_no_state() {
    let rendered = tag("rust <x>").render();
    assert!(rendered.contains("rust &lt;x&gt;"), "{rendered}");
    assert!(!rendered.contains("mj-badge--"), "{rendered}");
}

/// A component nobody tests is a promise nobody holds, and one nobody draws is measured and
/// shown nowhere. The components are read from the kit's own source, so a new one is asked for
/// all of it the day it is written.
#[test]
fn every_component_is_drawn_tested_and_measured() {
    let all = components();
    assert!(all.len() > 20, "only {} components were read", all.len());
    for c in &all {
        assert!(
            !c.markup.is_empty(),
            "{} has no sample in gallery.rs",
            c.name
        );
        assert!(
            !c.tests.is_empty(),
            "{} is run by no test of the kit",
            c.name
        );
        assert!(
            !c.properties.is_empty(),
            "{} is held by no property",
            c.name
        );
        assert!(!c.summary.is_empty(), "{} says nothing of itself", c.name);
    }
    let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
    for sample in gallery() {
        assert!(
            names.contains(&sample.name),
            "{} draws no component",
            sample.name
        );
    }
    assert!(!names.contains(&"css_word"), "a word is not a component");
    // a signature that spans lines is read whole
    assert!(
        names.contains(&"filters") && names.contains(&"kpis"),
        "{names:?}"
    );
}
