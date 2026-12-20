//! Prose a record carries, drawn as prose: the sentences of a milestone's problem and
//! outcome, an issue's objective, a list of acceptance criteria.
//!
//! The plan's records are written by people, in the light markup people write without
//! thinking — a `code span`, a **strong** word, a [link](https://example.org), a list — and
//! they name other records by their ids. Drawn as one escaped string, all of that is noise
//! and every id is a dead end. Here the markup is drawn as markup and every id of a record
//! the plan actually holds is a link to it, so a reader walks from a milestone's problem to
//! the issue it names by clicking the name.
//!
//! This is not a Markdown implementation and does not grow into one: it draws inline markup
//! and flat lists, which is everything a YAML string of the plan holds. Nothing it is given
//! is ever written as markup — every byte of a record goes through the builder's escaping —
//! and a link is drawn only to an `http`/`https` address or to a record known to exist.

use std::collections::BTreeSet;

use crate::capability::Context;
use crate::cockpit::html::{el, text, El, Node};

use super::source::{ask_all, Source};
use super::view::{items, text as field};

/// Where an issue opens, whatever the page that names it is filtered by.
pub(super) fn issue_href(id: &str) -> String {
    format!("{}?issue={id}#issue", super::prs::ROUTE)
}

/// The records prose may name: an id is a link only when the plan holds the record.
#[derive(Debug, Default, Clone)]
pub struct Known {
    /// Every issue id of the plan.
    pub issues: BTreeSet<String>,
    /// Every milestone id of the plan.
    pub milestones: BTreeSet<String>,
}

impl Known {
    /// Where a word leads, when it names a record the plan holds.
    fn href(&self, word: &str) -> Option<String> {
        if self.issues.contains(word) {
            Some(issue_href(word))
        } else if self.milestones.contains(word) {
            Some(super::milestone::href(word))
        } else {
            None
        }
    }
}

impl Known {
    /// Where a word of prose leads, and how many of its last bytes are not part of the name: a
    /// hyphen belongs to a milestone's id and not to an issue's, so `I2972-I2975` and
    /// `I2972-style` name the issue they begin with.
    fn named(&self, word: &str) -> Option<(String, usize)> {
        let whole = self.href(word).map(|href| (href, 0));
        whole.or_else(|| {
            let (head, _) = word.split_once('-')?;
            let held = self.issues.contains(head);
            held.then(|| (issue_href(head), word.len() - head.len()))
        })
    }
}

/// The records a screen's prose may name, read from the plan's own answers: every issue and
/// every milestone it holds (I2914). A screen that draws a sentence somebody typed — a command's
/// summary, a worker's announced intent — asks this once and draws the sentence with [`inline`],
/// so no id of a record is ever shown as text that leads nowhere.
pub fn known_of(ctx: &Context) -> Known {
    const ISSUES: Source = Source::of("plan.issues");
    const ROADMAP: Source = Source::of("plan.roadmap");
    let plan = ask_all(ctx, &[ISSUES, ROADMAP]);
    Known {
        issues: items(&plan[&ISSUES], "/issues")
            .iter()
            .map(|x| field(x, "id"))
            .collect(),
        milestones: items(&plan[&ROADMAP], "/milestones")
            .iter()
            .map(|m| field(m, "id"))
            .collect(),
    }
}

/// A table cell holding one line of prose, drawn as [`inline`].
pub fn cell(line: &str, known: &Known) -> El {
    el("td").nodes(inline(line.trim(), known))
}

/// A link target a record may carry: an absolute web address and nothing else. A record is
/// text somebody typed, and `javascript:` is text somebody can type.
fn is_web(href: &str) -> bool {
    href.starts_with("https://") || href.starts_with("http://")
}

/// Whether a character can be part of a record's id (`I2400`, `M004`, `development-runtime`).
fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Plain text with every word that names a known record drawn as a link to it.
fn linked(run: &str, known: &Known, out: &mut Vec<Node>) {
    let mut plain = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, plain: &mut String, out: &mut Vec<Node>| match known.named(word)
    {
        Some((href, rest)) => {
            let tail = word.split_off(word.len() - rest);
            if !plain.is_empty() {
                out.push(text(std::mem::take(plain)));
            }
            out.push(Node::Element(
                el("a")
                    .class("mj-ui-link mj-ui-mono")
                    .attr("href", href)
                    .text(std::mem::take(word)),
            ));
            plain.push_str(&tail);
        }
        None => plain.push_str(&std::mem::take(word)),
    };
    for c in run.chars() {
        if is_id_char(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut plain, out);
            plain.push(c);
        }
    }
    flush(&mut word, &mut plain, out);
    if !plain.is_empty() {
        out.push(text(plain));
    }
}

/// The first `open … close` span in `s`: what precedes it, what it holds, and what follows.
fn span<'a>(s: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let start = s.find(open)?;
    let inner_from = start + open.len();
    let end = s[inner_from..].find(close)? + inner_from;
    (end > inner_from).then(|| (&s[..start], &s[inner_from..end], &s[end + close.len()..]))
}

/// A `[label](address)` at the start of what follows `before`.
fn link(s: &str) -> Option<(&str, &str, &str, &str)> {
    let (before, label, rest) = span(s, "[", "]")?;
    let rest = rest.strip_prefix('(')?;
    let (address, after) = rest.split_once(')')?;
    Some((before, label, address, after))
}

/// One line of prose as nodes: code spans, strong words and links drawn as what they are,
/// every known record id a link, everything else text.
pub fn inline(line: &str, known: &Known) -> Vec<Node> {
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        let code = span(rest, "`", "`").map(|(b, i, a)| (b.len(), 0, b, i, "", a));
        let strong = span(rest, "**", "**").map(|(b, i, a)| (b.len(), 1, b, i, "", a));
        let anchor = link(rest).map(|(b, l, h, a)| (b.len(), 2, b, l, h, a));
        // the markup that opens first is the one this stretch of the line is
        let Some((_, kind, before, inner, address, after)) =
            [code, strong, anchor].into_iter().flatten().min()
        else {
            linked(rest, known, &mut out);
            return out;
        };
        linked(before, known, &mut out);
        out.push(match kind {
            0 => Node::Element(el("code").class("mj-ui-code").text(inner)),
            1 => Node::Element(el("strong").nodes(inline(inner, known))),
            _ if is_web(address) => Node::Element(
                el("a")
                    .class("mj-ui-link")
                    .attr("href", address)
                    .attr("rel", "noopener noreferrer")
                    .nodes(inline(inner, known)),
            ),
            // an address this does not follow: the label is read, the address is shown
            _ => text(format!("{inner} ({address})")),
        });
        rest = after;
    }
}

/// One line of prose for a place that is already a link or a heading: code spans and strong
/// words are drawn, and nothing in it is a link, because a link may not hold another.
pub fn label(line: &str) -> Vec<Node> {
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        let code = span(rest, "`", "`").map(|(b, i, a)| (b.len(), "code", b, i, a));
        let strong = span(rest, "**", "**").map(|(b, i, a)| (b.len(), "strong", b, i, a));
        let Some((_, tag, before, inner, after)) = [code, strong].into_iter().flatten().min()
        else {
            break;
        };
        if !before.is_empty() {
            out.push(text(before));
        }
        out.push(Node::Element(if tag == "code" {
            el(tag).class("mj-ui-code").text(inner)
        } else {
            el(tag).nodes(label(inner))
        }));
        rest = after;
    }
    if !rest.is_empty() {
        out.push(text(rest));
    }
    out
}

/// The title of a record in a row that is a link to it, drawn as [`label`].
pub fn title(line: &str) -> El {
    el("span").class("mj-ui-cell-title").nodes(label(line))
}

/// A paragraph of prose; the empty string draws nothing a reader would take for content.
pub fn paragraph(prose: &str, known: &Known) -> El {
    el("p")
        .class("mj-ui-prose")
        .nodes(inline(prose.trim(), known))
}

/// A list of prose lines, each drawn as [`inline`].
pub fn bullets(lines: &[String], known: &Known) -> El {
    el("ul").class("mj-ui-prose-list").children(
        lines
            .iter()
            .map(|line| el("li").nodes(inline(line.trim(), known))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known {
            issues: ["I2400".to_string()].into(),
            milestones: ["M004".to_string(), "development-runtime".to_string()].into(),
        }
    }

    fn drawn(line: &str) -> String {
        el("p").nodes(inline(line, &known())).render()
    }

    /// An id a hyphen follows is still the id of a record the plan holds.
    #[test]
    fn an_id_that_begins_a_hyphened_word_is_a_link_and_the_rest_is_text() {
        let html = drawn(
            "Units I2400-I2403, a I2400-style name, I9999-x, M004-x and development-runtime.",
        );
        let link = r#"<a class="mj-ui-link mj-ui-mono" href="/ui/prs?issue=I2400#issue">I2400</a>"#;
        assert!(
            html.contains(&format!("Units {link}-I2403, a {link}-style name")),
            "{html}"
        );
        assert!(html.contains("I9999-x, M004-x and <a"), "{html}");
        assert!(html.contains(">development-runtime</a>."), "{html}");
    }

    /// A title stands inside its row's link: its code is code, and nothing in it is a link.
    #[test]
    fn a_label_draws_code_and_strong_words_and_never_a_link() {
        let html = title("`set -e` is **not `x`** <b> see I2400 [a](https://a.example)").render();
        assert!(
            html.contains("<code class=\"mj-ui-code\">set -e</code> is "),
            "{html}"
        );
        assert!(
            html.contains("<strong>not <code class=\"mj-ui-code\">x</code></strong>"),
            "{html}"
        );
        assert!(html.contains("&lt;b&gt; see I2400"), "{html}");
        assert!(!html.contains("<a"), "{html}");
        assert!(title("one ` tick").render().contains("one ` tick"));
    }

    #[test]
    fn markup_is_drawn_and_a_known_record_is_a_link_to_it() {
        let html = drawn("Run `majordomus bench` for **every** command, see I2400 and M004.");
        assert!(
            html.contains("<code class=\"mj-ui-code\">majordomus bench</code>"),
            "{html}"
        );
        assert!(html.contains("<strong>every</strong>"), "{html}");
        assert!(html.contains("?issue=I2400#issue\">I2400</a>"), "{html}");
        assert!(
            html.contains("?milestone=M004#milestone\">M004</a>"),
            "{html}"
        );
        assert!(html.ends_with(".</p>"), "{html}");
    }

    #[test]
    fn an_id_the_plan_does_not_hold_is_text_and_a_longer_word_is_not_an_id() {
        let html = drawn("I9999 is unknown, and XI2400 and I24000 are other words.");
        assert!(!html.contains("<a"), "{html}");
        // an id made of words is matched whole
        assert!(drawn("part of development-runtime now").contains(">development-runtime</a>"));
    }

    #[test]
    fn a_web_link_is_followed_and_any_other_address_is_only_shown() {
        let web = drawn("see [the docs](https://example.org/a?b=1) for **[more](https://x.y)**");
        assert!(web.contains("href=\"https://example.org/a?b=1\""), "{web}");
        assert!(web.contains("rel=\"noopener noreferrer\""), "{web}");
        assert!(web.contains("<strong><a"), "{web}");
        let hostile = drawn("click [here](javascript:alert(1)) or [there](/etc/passwd)");
        assert!(!hostile.contains("href"), "{hostile}");
        assert!(hostile.contains("here (javascript:alert(1"), "{hostile}");
    }

    #[test]
    fn whatever_a_record_holds_is_escaped_and_unclosed_markup_is_text() {
        let html = drawn("<script>alert(1)</script> `<b>` and a lone ` or ** or [x](");
        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(
            html.contains("<code class=\"mj-ui-code\">&lt;b&gt;</code>"),
            "{html}"
        );
        assert!(html.contains("a lone ` or ** or [x]("), "{html}");
        // empty markup is the characters it is made of
        assert!(drawn("an empty `` span").contains("an empty `` span"));
    }

    #[test]
    fn a_paragraph_and_a_list_draw_every_line() {
        let k = known();
        assert_eq!(
            paragraph("  one `two`  ", &k).render(),
            "<p class=\"mj-ui-prose\">one <code class=\"mj-ui-code\">two</code></p>"
        );
        let list = bullets(&["first I2400".into(), "second".into()], &k).render();
        assert!(
            list.starts_with("<ul class=\"mj-ui-prose-list\"><li>first <a"),
            "{list}"
        );
        assert!(list.ends_with("<li>second</li></ul>"), "{list}");
    }
}
