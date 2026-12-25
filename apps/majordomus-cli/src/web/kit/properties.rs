//! What holds for every component whatever it is given: generated words, counts and pages.

use proptest::prelude::*;

use super::nav::page_numbers;
use super::*;
use crate::cockpit::html::{el, text, El};

/// The elements of `html` balance: every tag opened is closed in order, a void one excepted.
fn balanced(html: &str) -> Result<(), String> {
    const VOID: &[&str] = &["input", "br", "hr", "img", "meta", "link", "wbr"];
    let mut open: Vec<&str> = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        // an attribute's value may hold any character but the quote that ends it
        let mut quoted = false;
        let end = rest
            .find(|c: char| {
                quoted ^= c == '"';
                c == '>' && !quoted
            })
            .ok_or("a tag never ends")?;
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if open.pop() != Some(name) {
                return Err(format!("</{name}> closes nothing open"));
            }
            continue;
        }
        let name = tag.split([' ', '/']).next().unwrap_or_default();
        if !VOID.contains(&name) && !tag.ends_with('/') {
            open.push(name);
        }
    }
    open.is_empty()
        .then_some(())
        .ok_or(format!("left open: {open:?}"))
}

/// Every component that takes words, given these.
fn given(w: &str) -> Vec<El> {
    vec![
        page_head(PageHead {
            title: w.into(),
            eyebrow: Some(w.into()),
            sub: Some(w.into()),
            lead: Some(w.into()),
            ..Default::default()
        }),
        panel(Panel::new(w, el("p").text(w)).sub(w).label(w)),
        deferred(w, w, w, w),
        more(w, w, w),
        kpi(Tile::new(w, w, w).title(w)),
        facts(vec![(w, text(w))]),
        fact(w, el("b").text(w)),
        table(&[w], vec![el("tr").child(el("td").text(w))]),
        timeline(vec![Moment {
            at: w.into(),
            shown: w.into(),
            title: w.into(),
            detail: el("p").text(w),
        }]),
        log(vec![Line {
            at: w.into(),
            stream: w.into(),
            text: w.into(),
        }]),
        badge(w, w),
        word_badge(w),
        tag(w),
        alert(w, w),
        empty(w),
        select(
            w,
            w,
            vec![Choice {
                value: w.into(),
                label: w.into(),
            }],
            Some(w),
        ),
        search("q", w, w, w),
        filters(w, vec![], vec![("keep", w.into())], Some(w)),
        breadcrumbs(&[(w.into(), Some(w.into())), (w.into(), None)]),
        tabs(
            w,
            vec![Tab {
                label: w.into(),
                count: None,
                href: w.into(),
                current: true,
            }],
        ),
    ]
}

#[test]
fn every_sample_is_whole_and_draws_the_same_twice() {
    for sample in gallery() {
        let html = (sample.draw)().render();
        assert_eq!(balanced(&html), Ok(()), "{}: {html}", sample.name);
        assert_eq!(html, (sample.draw)().render(), "{}", sample.name);
    }
}

#[test]
fn the_balance_check_refuses_what_is_not_whole() {
    for broken in ["<p>", "</p>", "<p><b></p></b>", "<p"] {
        assert!(balanced(broken).is_err(), "{broken}");
    }
    assert_eq!(balanced("<p title=\"a > b\">x<br></p>"), Ok(()));
}

proptest! {
    /// Words from a record cannot add an element or end an attribute: a component draws the
    /// same elements whatever they say.
    #[test]
    fn no_words_change_what_a_component_is(w in "[a-z<>&\"'/= ]{1,40}") {
        for drawn in given(&w) {
            let html = drawn.render();
            prop_assert_eq!(balanced(&html), Ok(()), "{}", html);
        }
        let hostile = format!("\"><script>{w}</script>");
        for drawn in given(&hostile) {
            let html = drawn.render();
            prop_assert!(!html.contains("<script"), "{}", html);
        }
    }

    /// A page asked for is always a page there is, its range is inside the listing, and the
    /// pages together hold every entry once.
    #[test]
    fn the_pages_of_a_listing_hold_it_once(page in 0usize..500, per in 1usize..100, total in 0usize..5000) {
        let w = Window::new(page, per, total);
        prop_assert!(w.page >= 1 && w.page <= w.pages());
        prop_assert!(w.range().end <= total);
        let held: usize = (1..=w.pages()).map(|p| Window::new(p, per, total).range().len()).sum();
        prop_assert_eq!(held, total);
        prop_assert_eq!(balanced(&pagination(w, |n| format!("?page={n}")).render()), Ok(()));
    }

    /// The links offered rise, hold the current page, the first and the last, and stay few.
    #[test]
    fn the_page_links_rise_and_stay_few(pages in 1usize..2000, at in 0usize..2000) {
        let current = at % pages + 1;
        let shown: Vec<usize> = page_numbers(current, pages).into_iter().flatten().collect();
        prop_assert!(shown.windows(2).all(|p| p[0] < p[1]), "{:?}", shown);
        for n in [1, current, pages] {
            prop_assert!(shown.contains(&n), "{} in {:?}", n, shown);
        }
        prop_assert!(page_numbers(current, pages).len() <= 7);
    }

    /// Any count, more done than there is included, draws a whole meter.
    #[test]
    fn a_meter_is_whole_for_any_count(done in proptest::option::of(0u64..1_000_000), total in proptest::option::of(0u64..1_000_000)) {
        prop_assert_eq!(balanced(&meter(done, total).render()), Ok(()));
    }
}
