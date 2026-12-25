//! Where a reader is and where they can go from here: the trail, the tabs of a list, the pages.

use crate::cockpit::html::{el, El};

/// The trail from the root of a surface to the page, label and href; the last has no href.
pub fn breadcrumbs(trail: &[(String, Option<String>)]) -> El {
    if trail.is_empty() {
        return el("div").class("mj-hidden");
    }
    let mut list = el("ol").class("mj-crumbs");
    for (label, href) in trail {
        list = list.child(el("li").child(match href {
            Some(h) => el("a").attr("href", h.clone()).text(label),
            None => el("span").attr("aria-current", "page").text(label),
        }));
    }
    el("nav").attr("aria-label", "Breadcrumb").child(list)
}

/// One tab of [`tabs`].
pub struct Tab {
    /// What it shows.
    pub label: String,
    /// How many are behind it.
    pub count: Option<u64>,
    /// Where it leads.
    pub href: String,
    /// Whether it is the one in force.
    pub current: bool,
}

/// The parts of a list as tabs, each a link, so the part in view is an address. On a narrow
/// screen the row scrolls inside itself.
pub fn tabs(label: &str, tabs: Vec<Tab>) -> El {
    el("nav")
        .class("mj-tabbar")
        .attr("aria-label", label)
        .children(tabs.into_iter().map(|t| {
            el("a")
                .class("mj-tabbar-tab")
                .attr("href", t.href)
                .attr_if("aria-current", t.current.then_some("page"))
                .text(t.label)
                .children(
                    t.count
                        .map(|n| el("span").class("mj-tabbar-count").text(n.to_string())),
                )
        }))
}

/// How many rows a listing shows at once before it is paged. A control plane is read a
/// screenful at a time; a page that renders every one of nine hundred rows is a file
/// dump with a header on it.
pub const PER_PAGE: usize = 50;

/// The window a listing is showing of its result set. The page number is a view
/// parameter and lives in the URL, so a window is a deep link like every other state
/// a surface holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// The page being shown, 1-based and never past the last one.
    pub page: usize,
    /// How many rows a page holds.
    pub per_page: usize,
    /// How many rows matched, before the window was taken.
    pub total: usize,
}

impl Window {
    /// The window a request asks for, clamped to what the result set has: page 0 and page
    /// 900 of a 3-page listing are both a page that exists.
    pub fn new(page: usize, per_page: usize, total: usize) -> Self {
        let per_page = per_page.max(1);
        let pages = total.div_ceil(per_page).max(1);
        Self {
            page: page.clamp(1, pages),
            per_page,
            total,
        }
    }

    /// How many pages the result set has; never zero, because an empty listing still has
    /// a page to show its empty state on.
    pub fn pages(&self) -> usize {
        self.total.div_ceil(self.per_page).max(1)
    }

    /// The half-open range of rows this window covers, for slicing the matches.
    pub fn range(&self) -> std::ops::Range<usize> {
        let start = (self.page - 1) * self.per_page;
        start..(start + self.per_page).min(self.total)
    }
}

/// The page numbers a pagination control offers: the first, the last, the neighbours of
/// the current one, and a gap marker for what is skipped. Nine hundred pages must not
/// render nine hundred links.
pub(super) fn page_numbers(current: usize, pages: usize) -> Vec<Option<usize>> {
    let mut wanted: Vec<usize> = [1, pages]
        .into_iter()
        .chain(current.saturating_sub(1).max(1)..=(current + 1).min(pages))
        .filter(|n| *n >= 1 && *n <= pages)
        .collect();
    wanted.sort_unstable();
    wanted.dedup();

    let mut out = Vec::with_capacity(wanted.len() + 2);
    let mut previous = 0usize;
    for n in wanted {
        if previous != 0 && n > previous + 1 {
            out.push(None);
        }
        out.push(Some(n));
        previous = n;
    }
    out
}

/// Pagination over a listing: what is being shown, and the way to the rest of it.
///
/// `href` builds the URL of one page — the caller owns the listing's filters and puts
/// them back into every link, so paging never drops a filter and a link can be sent to
/// somebody as it is.
pub fn pagination(w: Window, href: impl Fn(usize) -> String) -> El {
    if w.total == 0 {
        return el("div").class("mj-hidden");
    }
    let range = w.range();
    let summary = el("p").class("mj-pagination-summary").text(format!(
        "{}–{} of {}",
        range.start + 1,
        range.end,
        w.total
    ));
    if w.pages() == 1 {
        return el("nav").class("mj-pagination").child(summary);
    }

    let step = |label: &str, to: Option<usize>| {
        let li = el("li");
        match to {
            Some(n) => li.child(
                el("a")
                    .class("mj-page-link")
                    .attr("href", href(n))
                    .attr("rel", if n < w.page { "prev" } else { "next" })
                    .text(label),
            ),
            None => li.child(
                el("span")
                    .class("mj-page-link mj-page-link--disabled")
                    .attr("aria-disabled", "true")
                    .text(label),
            ),
        }
    };

    let mut list = el("ul")
        .class("mj-pagination-list")
        .child(step("Previous", (w.page > 1).then(|| w.page - 1)));
    for slot in page_numbers(w.page, w.pages()) {
        list = list.child(match slot {
            Some(n) if n == w.page => el("li").child(
                el("span")
                    .class("mj-page-link mj-page-link--current")
                    .attr("aria-current", "page")
                    .text(n.to_string()),
            ),
            Some(n) => el("li").child(
                el("a")
                    .class("mj-page-link")
                    .attr("href", href(n))
                    .attr("aria-label", format!("Page {n}"))
                    .text(n.to_string()),
            ),
            None => el("li").child(
                el("span")
                    .class("mj-page-gap")
                    .attr("aria-hidden", "true")
                    .text("…"),
            ),
        });
    }
    list = list.child(step("Next", (w.page < w.pages()).then(|| w.page + 1)));

    el("nav")
        .class("mj-pagination")
        .attr("aria-label", "Pagination")
        .child(summary)
        .child(list)
}
