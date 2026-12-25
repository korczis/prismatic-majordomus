//! What holds a page together: its head, the panels under it, and the grid they stand in.

use crate::cockpit::html::{el, El};
use crate::ui::icons::icon;

/// The head of a page: what it is, in one heading, one line and one sentence.
#[derive(Default)]
pub struct PageHead {
    /// The heading's own id, where something links to it or names it.
    pub id: Option<&'static str>,
    /// The icon beside the heading and the tone it is drawn in.
    pub glyph: Option<(String, String)>,
    /// The screen's name, above the title of the one record the page is about.
    pub eyebrow: Option<String>,
    /// The heading.
    pub title: String,
    /// One line under the heading: what the page shows.
    pub sub: Option<String>,
    /// One more sentence, for a reader who is new to it.
    pub lead: Option<String>,
    /// What a reader can do from here.
    pub actions: Vec<El>,
}

/// The head of a page. The actions stand beside the heading on a wide screen and beneath it on
/// a narrow one.
pub fn page_head(head: PageHead) -> El {
    let mut title = el("h1").class("mj-page-title").text(head.title);
    if let Some(id) = head.id {
        title = title.attr("id", id);
    }
    let text = el("div")
        .class("mj-page-text")
        .children(
            head.eyebrow
                .map(|e| el("p").class("mj-page-eyebrow").text(e)),
        )
        .child(title)
        .children(head.sub.map(|s| el("p").class("mj-page-subtitle").text(s)))
        .children(head.lead.map(|l| el("p").class("mj-page-lead").text(l)));
    let glyph = head.glyph.map(|(name, tone)| {
        el("span")
            .class(format!("mj-page-glyph mj-tone--{tone}"))
            .child(icon(&name))
    });
    el("header")
        .class("mj-page-head")
        .children(glyph)
        .child(text)
        .children(
            (!head.actions.is_empty())
                .then(|| el("div").class("mj-page-actions").children(head.actions)),
        )
}

/// A panel: the one container a page's content sits in.
pub struct Panel {
    /// The accessible name, when the heading's own words are not it.
    pub label: Option<String>,
    /// The heading: words, or words and an identifier that leads to what it names.
    pub title: El,
    /// One line under the heading.
    pub sub: Option<String>,
    /// What stands at the far side of the head: a link to the whole, a badge.
    pub aside: Option<El>,
    /// The content.
    pub body: El,
}

impl Panel {
    /// A panel whose heading is plain words.
    pub fn new(title: impl Into<String>, body: El) -> Self {
        Panel {
            label: None,
            title: el("h2").class("mj-panel-title").text(title),
            sub: None,
            aside: None,
            body,
        }
    }

    /// With the line under the heading.
    pub fn sub(mut self, sub: impl Into<String>) -> Self {
        self.sub = Some(sub.into());
        self
    }

    /// With `aside` at the far side of the head.
    pub fn aside(mut self, aside: Option<El>) -> Self {
        self.aside = aside;
        self
    }

    /// With an accessible name of its own.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Draw a panel.
pub fn panel(p: Panel) -> El {
    let head = el("header")
        .class("mj-panel-head")
        .child(
            el("div")
                .class("mj-panel-heading")
                .child(p.title)
                .children(p.sub.map(|s| el("p").class("mj-panel-sub").text(s))),
        )
        .children(p.aside);
    el("section")
        .class("mj-panel")
        .attr_if("aria-label", p.label)
        .child(head)
        .child(el("div").class("mj-panel-body").child(p.body))
}

/// The place of a panel whose answer is slow: drawn at once with a link to the panel's own
/// page, and filled by the script from `src` once the screen has painted. Without a script the
/// link is the way to it, so nothing is lost and nothing holds the screen back.
pub fn deferred(title: &str, sub: &str, src: &str, open: &str) -> El {
    panel(
        Panel::new(title, el("a").class("mj-link").attr("href", src).text(open))
            .sub(sub)
            .label(title),
    )
    .attr("data-panel-src", src)
    .attr("aria-busy", "false")
}

/// The link from a summary to the whole of it: `label`, and in full for a screen reader.
pub fn more(href: &str, label: &str, about: &str) -> El {
    el("a")
        .class("mj-more")
        .attr("href", href)
        .attr("aria-label", format!("{label}: {about}"))
        .child(el("span").text(label))
        .child(icon("arrow-right"))
}

/// The two-column grid a page's panels stand in; one column on a narrow screen.
pub fn grid(panels: Vec<El>) -> El {
    el("div").class("mj-panels").children(panels)
}

/// A panel over the whole width of the grid.
pub fn wide(panel: El) -> El {
    el("div").class("mj-span").child(panel)
}

/// Blocks one beneath another, at the page's own distance.
pub fn stack(blocks: Vec<El>) -> El {
    el("div").class("mj-blocks").children(blocks)
}
