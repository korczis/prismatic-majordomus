//! A document of the repository, drawn as a document: headings, lists, tables, code and
//! diagrams, for every surface the executable renders (I2656).
//!
//! The parser is `pulldown-cmark` and the grammar is the one the published site reads. Four
//! things are decided here and not by the parser, because a document is repository content and
//! the page that shows it is not:
//!
//! - **No markup passes.** Raw HTML in a document is shown as the text it is.
//! - **A link leads somewhere allowed.** `http`, `https`, `mailto`, a fragment, or a path the
//!   page's own resolver maps; anything else, `javascript:` first, is its words alone.
//! - **A heading has an address.** Its identity is its words' slug behind [`PART`], so no
//!   heading takes an id the page uses, and a link to a part of a document leads to it.
//! - **A diagram is a diagram.** A `mermaid` fence is the element the one diagram viewer
//!   draws (`share/design/js/diagrams.js`), named so that it has an address; without a script
//!   its source is what stands there.

use std::collections::BTreeMap;

use pulldown_cmark::{
    html, CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

use crate::cockpit::html::{el, escape, El};

/// What stands before the slug of a heading in its id and in every link to it.
const PART: &str = "doc-";

/// How a page draws a document it holds.
pub struct Page<'a> {
    /// The document's own path in the repository, which its relative links start from.
    pub path: &'a str,
    /// The level the document's first heading takes, so the page keeps its one `h1`.
    pub top: u8,
    /// Where the page of a repository path is, or nothing when this surface has none.
    pub resolve: &'a dyn Fn(&str) -> Option<String>,
}

/// `source` as the element a page puts into its body.
pub fn document(source: &str, page: &Page<'_>) -> El {
    let mut out = String::with_capacity(source.len() * 3 / 2);
    html::push_html(&mut out, events(body(source), page).into_iter());
    el("div").class("mj-doc").raw(out)
}

/// The script a page that shows a diagram loads: the site's own viewer, which fetches the
/// pinned Mermaid build itself once the page is there (ADR 0152). `None` when the page holds no
/// diagram, or when this distribution was built without the library and the diagram's source is
/// what a reader gets.
pub fn viewer(page: &str, viewer: Option<(String, String)>) -> Option<String> {
    let (script, library) = viewer.filter(|_| page.contains("<pre class=\"mermaid\""))?;
    let script = el("script")
        .flag("defer")
        .attr("src", script)
        .attr("data-mermaid-src", library)
        .render();
    Some(page.replacen("</head>", &format!("{script}</head>"), 1))
}

/// The document without its front matter, which is data and is shown as data.
fn body(source: &str) -> &str {
    source
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map_or(source, |(_, body)| body)
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

/// The word a fence declares, without what may follow it (`bash,no_run`, `rust ignore`).
fn language(info: &str) -> &str {
    info.split([',', ' ', '{']).next().unwrap_or_default()
}

fn events<'a>(source: &'a str, page: &Page<'_>) -> Vec<Event<'a>> {
    let mut out = Vec::new();
    let mut shift = None;
    let mut open = Vec::new();
    let mut diagrams = 0usize;
    let mut fence: Option<(String, String)> = None;
    let mut heading = 0usize;
    let mut parts: BTreeMap<String, usize> = BTreeMap::new();
    for event in Parser::new_ext(source, options()) {
        match event {
            Event::Html(t) | Event::InlineHtml(t) => out.push(Event::Text(t)),
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => {
                heading = out.len();
                let by = *shift.get_or_insert(page.top.saturating_sub(level as u8));
                out.push(Event::Start(Tag::Heading {
                    level: lower(level, by),
                    id,
                    classes,
                    attrs,
                }));
            }
            Event::End(TagEnd::Heading(level)) => {
                let words: String = out[heading..]
                    .iter()
                    .filter_map(|e| match e {
                        Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                        _ => None,
                    })
                    .collect();
                if let Event::Start(Tag::Heading { id, .. }) = &mut out[heading] {
                    *id = part(&words, &mut parts).map(CowStr::from);
                }
                out.push(Event::End(TagEnd::Heading(lower(
                    level,
                    shift.unwrap_or(0),
                ))));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                fence = Some((
                    match kind {
                        CodeBlockKind::Fenced(info) => info.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    },
                    String::new(),
                ));
            }
            Event::Text(t) if fence.is_some() => {
                if let Some((_, code)) = fence.as_mut() {
                    code.push_str(&t);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let (info, code) = fence.take().unwrap_or_default();
                out.push(raw(if language(&info) == "mermaid" {
                    diagrams += 1;
                    format!(
                        "<pre class=\"mermaid\" id=\"diagram-{diagrams}\" tabindex=\"0\">{}</pre>\n",
                        escape(&code)
                    )
                } else {
                    // the one engine every surface highlights with (ADR 0166 §7)
                    crate::cockpit::view::code(&info, code).render()
                }));
            }
            Event::Start(Tag::Table(columns)) => {
                out.push(raw("<div class=\"mj-table-wrap\" tabindex=\"0\">".into()));
                out.push(Event::Start(Tag::Table(columns)));
            }
            Event::End(TagEnd::Table) => {
                out.push(Event::End(TagEnd::Table));
                out.push(raw("</div>\n".into()));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let to = target(&dest_url, page);
                open.push(to.is_some());
                if let Some(to) = to {
                    let dest_url = CowStr::from(to);
                    out.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                }
            }
            Event::End(TagEnd::Link) => {
                if open.pop() == Some(true) {
                    out.push(Event::End(TagEnd::Link));
                }
            }
            // the picture is a file this surface does not serve: its words stand for it
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => {}
            other => out.push(other),
        }
    }
    out
}

/// The id of a heading that says `words`: a second heading of the same words is numbered, as
/// every forge numbers it, and one with no letter or digit has none.
fn part(words: &str, taken: &mut BTreeMap<String, usize>) -> Option<String> {
    let slug = crate::entity::slug(words);
    if slug.is_empty() {
        return None;
    }
    let seen = taken.entry(slug.clone()).or_default();
    *seen += 1;
    Some(match *seen {
        1 => format!("{PART}{slug}"),
        n => format!("{PART}{slug}-{}", n - 1),
    })
}

/// The fragment that leads to the part of a document `named` names.
fn fragment(named: &str) -> String {
    format!("#{PART}{}", crate::entity::slug(named))
}

fn raw<'a>(markup: String) -> Event<'a> {
    Event::Html(CowStr::from(markup))
}

/// `level` moved down by `by`, and never past the last there is.
fn lower(level: HeadingLevel, by: u8) -> HeadingLevel {
    HeadingLevel::try_from(usize::from(level as u8 + by).min(6)).unwrap_or(HeadingLevel::H6)
}

/// Where a link of the document leads, when it may lead anywhere.
fn target(to: &str, page: &Page<'_>) -> Option<String> {
    let scheme = to.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    match scheme.as_deref() {
        Some("http" | "https" | "mailto") => Some(to.to_string()),
        Some(s)
            if s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) =>
        {
            None
        }
        _ if to.starts_with('#') => Some(fragment(&to[1..])),
        _ if to.starts_with("//") => None,
        _ => {
            let (path, part) = to.split_once('#').map_or((to, None), |(p, f)| (p, Some(f)));
            let href = (page.resolve)(&beside(page.path, path)?)?;
            Some(part.map_or(href.clone(), |part| format!("{href}{}", fragment(part))))
        }
    }
}

/// The repository path `to` names from the document at `from`, or nothing when it climbs out
/// of the repository.
fn beside(from: &str, to: &str) -> Option<String> {
    let mut at: Vec<&str> = match to.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => from
            .rsplit_once('/')
            .map_or(Vec::new(), |(dir, _)| dir.split('/').collect()),
    };
    for part in to.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                at.pop()?;
            }
            name => at.push(name),
        }
    }
    Some(at.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(source: &str) -> String {
        let resolve =
            |to: &str| (to == "docs/OTHER.md").then(|| "/ui/docs?document=other".to_string());
        document(
            source,
            &Page {
                path: "docs/adr/ONE.md",
                top: 3,
                resolve: &resolve,
            },
        )
        .render()
    }

    #[test]
    fn a_document_is_drawn_under_the_pages_own_heading() {
        let html = drawn("---\nid: x\n---\n# One\n\n## Two\n\ntext **strong** `code`\n");
        assert_eq!(
            html,
            "<div class=\"mj-doc\"><h3 id=\"doc-one\">One</h3>\n<h4 id=\"doc-two\">Two</h4>\n<p>text <strong>strong</strong> <code>code</code></p>\n</div>"
        );
        assert!(
            drawn("###### Six\n").contains("<h6 id=\"doc-six\">"),
            "a deep heading is not moved past h6"
        );
        assert!(drawn("# a\n\n###### b\n").contains("<h6 id=\"doc-b\">b</h6>"));
    }

    #[test]
    fn no_markup_of_a_document_reaches_the_page() {
        let html = drawn("<script>alert(1)</script>\n\nand <img src=x onerror=y> inline\n");
        assert!(
            !html.contains("<script") && !html.contains("<img"),
            "{html}"
        );
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        let code = drawn("```\n</code></pre><b>out</b>\n```\n");
        assert!(!code.contains("<b>"), "{code}");
        let fence = drawn("```\"><b>x\ny\n```\n");
        assert!(!fence.contains("<b>"), "{fence}");
    }

    #[test]
    fn a_link_leads_only_where_it_may() {
        for (to, want) in [
            (
                "https://example.org/a?b=1",
                Some("https://example.org/a?b=1"),
            ),
            ("mailto:a@example.org", Some("mailto:a@example.org")),
            ("#part", Some("#doc-part")),
            ("../OTHER.md", Some("/ui/docs?document=other")),
            (
                "/docs/OTHER.md#part",
                Some("/ui/docs?document=other#doc-part"),
            ),
            ("../../../out.md", None),
            ("MISSING.md", None),
            ("javascript:alert(1)", None),
            ("JavaScript:alert(1)", None),
            ("data:text/html,x", None),
            ("//elsewhere.example", None),
        ] {
            let html = drawn(&format!("[words]({to})\n"));
            match want {
                Some(href) => assert!(
                    html.contains(&format!("href=\"{href}\">words</a>")),
                    "{to}: {html}"
                ),
                None => assert!(html.contains("<p>words</p>"), "{to}: {html}"),
            }
        }
        assert!(drawn("![a picture](x.png)\n").contains("<p>a picture</p>"));
    }

    #[test]
    fn a_diagram_is_an_element_the_viewer_draws_and_code_is_highlighted() {
        let html = drawn(
            "```mermaid\nflowchart LR\n  a --> b\n```\n\n```mermaid\nflowchart LR\n```\n\n```rust,no_run\nlet x = 1;\n```\n\n    indented\n",
        );
        assert!(html.contains("<pre class=\"mermaid\" id=\"diagram-1\" tabindex=\"0\">flowchart LR\n  a --&gt; b\n</pre>"), "{html}");
        assert!(html.contains("id=\"diagram-2\""), "{html}");
        assert!(
            html.contains("data-lang=\"rust\"") && html.contains("class=\"z-"),
            "{html}"
        );
        assert!(html.contains("indented"), "{html}");
    }

    #[test]
    fn a_page_loads_the_viewer_only_for_a_diagram_it_can_draw() {
        let files = || Some(("/a/diagrams.js".to_string(), "/a/mermaid.js".to_string()));
        let page = |body: &str| format!("<html><head></head><body>{body}</body></html>");
        let with = page("<pre class=\"mermaid\">x</pre>");
        assert_eq!(
            viewer(&with, files()).expect("a diagram").matches("<script defer src=\"/a/diagrams.js\" data-mermaid-src=\"/a/mermaid.js\"></script></head>").count(),
            1
        );
        assert_eq!(
            viewer(&with, None),
            None,
            "no library, no request that answers 404"
        );
        assert_eq!(viewer(&page("<pre>mermaid</pre>"), files()), None);
    }

    #[test]
    fn a_heading_has_an_address_and_a_link_to_it_leads_there() {
        let html =
            drawn("[go](#the-code-path)\n\n# The `code` path\n\n# The code path\n\n# ---- !\n");
        assert!(html.contains("href=\"#doc-the-code-path\""), "{html}");
        assert!(html.contains("<h3 id=\"doc-the-code-path\">"), "{html}");
        assert!(html.contains("<h3 id=\"doc-the-code-path-1\">"), "{html}");
        assert!(html.contains("<h3>---- !</h3>"), "no words, no id: {html}");
    }

    proptest::proptest! {
        /// Whatever a document says, no element of its own reaches the page and no link leads
        /// where none may.
        #[test]
        fn no_document_can_add_an_element_or_a_script(source in "([a-z#*_`~|<>\\[\\]()!:/&\"' \\-\n]|<script>|<img src=x onerror=y>|javascript:|```mermaid\n|```\n|\\]\\(){0,60}") {
            let html = drawn(&source);
            for tag in ["<script", "<img", "<iframe", "<style"] {
                proptest::prop_assert!(!html.contains(tag), "{:?}: {}", source, html);
            }
            for href in html.split("href=\"").skip(1) {
                proptest::prop_assert!(!href.to_ascii_lowercase().starts_with("javascript"), "{:?}: {}", source, html);
            }
            proptest::prop_assert_eq!(&html, &drawn(&source));
        }

        /// No relative path of a document climbs out of the repository.
        #[test]
        fn a_path_beside_a_document_stays_in_the_repository(to in "[a-z./]{0,30}") {
            if let Some(path) = beside("docs/adr/ONE.md", &to) {
                proptest::prop_assert!(!path.starts_with('/') && !path.split('/').any(|p| p == ".."), "{}", path);
            }
        }
    }

    #[test]
    fn a_table_scrolls_inside_itself() {
        let html = drawn("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n\n~~gone~~\n");
        assert!(
            html.contains("<div class=\"mj-table-wrap\" tabindex=\"0\"><table>"),
            "{html}"
        );
        assert!(html.contains("</table>\n</div>"), "{html}");
        assert!(
            html.contains("type=\"checkbox\"") && html.contains("<del>gone</del>"),
            "{html}"
        );
    }

    /// A second renderer would draw the same document differently on another surface
    /// (`project.a-document-is-drawn-as-a-document`).
    #[test]
    fn no_other_module_renders_markdown_or_writes_a_diagram_of_its_own() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>, read: &mut usize) {
            for entry in std::fs::read_dir(dir)
                .expect("a source directory")
                .flatten()
            {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found, read);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("web/markdown.rs")
                {
                    *read += 1;
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    if text.contains("pulldown_cmark") || text.contains("<pre class=\\\"mermaid") {
                        found.push(path.display().to_string());
                    }
                }
            }
        }
        let (mut found, mut read) = (Vec::new(), 0);
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
            &mut read,
        );
        assert!(read > 100, "only {read} files were read");
        assert_eq!(found, Vec::<String>::new());
    }
}
