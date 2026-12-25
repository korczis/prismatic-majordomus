//! Drawings typed as text in what this repository publishes.
//!
//! An architectural relationship is a `mermaid` block (rule
//! `project.a-diagram-is-drawn-not-typed`). [`find`] reads one document and names every block
//! that draws one in box art or arrows instead; [`check`] asks it of every published tree.
//!
//! A block is a Markdown fence, or an HTML `<pre>` or multi-line `<code>`, which declares its
//! language in `class` or `data-lang`. Three things are made of the same characters and are
//! not drawings: literal output fenced as what it is, a file listing, and a quoted comment.
//!
//! ```
//! use majordomus_cli::diagram::drawn::find;
//! let drawing = find("docs/A.md", "```text\nintent --> plan\n```\n");
//! assert_eq!((drawing[0].line, drawing[0].first.as_str()), (1, "intent --> plan"));
//! assert!(find("docs/A.md", "```mermaid\nflowchart LR\n  a --> b\n```\n").is_empty());
//! ```

use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::order::{canonical, OrderKey, Ordered};

/// Where a reader meets a drawing, and the files a block can be written in there.
/// `site/content` is a projection nobody edits and `campaigns` is kept byte for byte, so
/// neither is read.
const TREES: &[(&str, &[&str])] = &[
    (".ai/repo/adrs", &["md"]),
    (".ai/repo/rules", &["md"]),
    ("apps/majordomus-cli/src/ui", &["rs", "md", "html"]),
    ("docs", &["md", "html"]),
    ("handbook", &["md", "html", "tmpl"]),
    ("share/ui", &["js", "md", "html"]),
    ("site/content-src", &["md", "html"]),
    ("site/templates", &["md", "html"]),
];

/// Languages whose content is, by declaration, something other than a drawing.
const LITERAL: &[&str] = &[
    "bash",
    "console",
    "css",
    "diff",
    "html",
    "javascript",
    "js",
    "json",
    "python",
    "rust",
    "sh",
    "shell",
    "shell-session",
    "sql",
    "toml",
    "yaml",
    "yml",
    "zsh",
];

/// One relationship drawn in text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct Drawing {
    /// The document, relative to the repository root.
    pub path: String,
    /// The line its block starts at, counted from 1.
    pub line: usize,
    /// The language the block declares, `text` when it declares none.
    pub language: String,
    /// The first line of its content.
    pub first: String,
}

impl Ordered for Drawing {
    fn order_key(&self) -> OrderKey<'_> {
        let line = i64::try_from(self.line).unwrap_or(i64::MAX);
        OrderKey::grouped(&self.path, &self.first, &self.language).ranked(line)
    }
}

/// The verdict on every published tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DrawnReport {
    /// Whether the trees could be read at all. `false` is not a pass.
    pub measured: bool,
    /// Why they could not be read, when they could not.
    pub reason: Option<String>,
    /// How many documents were read.
    pub documents: usize,
    /// Every relationship typed as text, by document and line.
    pub drawings: Vec<Drawing>,
    /// What to write instead.
    pub remedy: String,
    /// `true` when the trees were read and nothing was found.
    pub passes: bool,
}

/// A block of a document: the language it declares, its content and its first line.
struct Block {
    language: String,
    body: String,
    line: usize,
}

fn pattern(source: &str) -> Regex {
    #[allow(clippy::expect_used)] // every pattern is a literal of this file and a test runs each
    Regex::new(source).expect("a pattern of this module")
}

/// An attribute list that survives a `>` inside a quoted value.
const ATTRIBUTES: &str = r#"((?:[^>"']|"[^"]*"|'[^']*')*)"#;

static FENCE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^([ \t]*)```([A-Za-z0-9_-]*)[ \t]*\r?$"));
static BOX: LazyLock<Regex> = LazyLock::new(|| pattern("[─│└┌┐┘├┤┬┴┼━┃╭╮╰╯]"));
static FLOW: LazyLock<Regex> =
    LazyLock::new(|| pattern("-->|──>|──►|─►|→|←|↓|↑|▶|▼|▲|◀|►|◄|<--|<─"));
static PLUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^\s*\+[-=]{2,}"));
static TREE: LazyLock<Regex> = LazyLock::new(|| pattern("[├└][─━]{2}"));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern("(?s)<!--.*?-->"));
static ANNOTATION: LazyLock<Regex> = LazyLock::new(|| pattern("(?m)#.*$"));
static DOC_COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^([ \t]*)//[/!] ?"));
static PRE: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?is)<pre\b{ATTRIBUTES}>(.*?)</pre\s*>")));
static CODE: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?is)<code\b{ATTRIBUTES}>(.*?)</code\s*>")));
static ONLY_CODE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?is)\A\s*<code\b{ATTRIBUTES}>(.*?)</code\s*>\s*\z"
    ))
});
static DECLARED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?i)\b(class|data-lang(?:uage)?)\s*=\s*(?:"([^"]*)"|'([^']*)')"#));
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| pattern("&(#x[0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-z]+);"));

/// The language an element declares; a layout class declares none.
fn declared(attributes: &str) -> Option<String> {
    let mut found = None;
    for c in DECLARED.captures_iter(attributes) {
        let value = c.get(2).or(c.get(3)).map_or("", |v| v.as_str());
        let language = value.split_whitespace().find_map(|token| {
            let token = token.to_ascii_lowercase();
            let bare = ["language-", "lang-", "highlight-"]
                .iter()
                .fold(token.as_str(), |t, prefix| {
                    t.strip_prefix(prefix).unwrap_or(t)
                });
            (bare == "mermaid" || LITERAL.contains(&bare)).then(|| bare.to_string())
        });
        // `data-lang` says what the block is; a class can only suggest it
        if language.is_some() && (found.is_none() || !c[1].eq_ignore_ascii_case("class")) {
            found = language;
        }
    }
    found
}

/// What a browser shows for the text of an element.
fn shown(text: &str) -> String {
    ENTITY
        .replace_all(text, |c: &Captures| {
            let name = &c[1];
            let code = name
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse));
            let character = match code {
                Some(number) => number.ok().and_then(char::from_u32),
                None => match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some('\u{a0}'),
                    "larr" => Some('←'),
                    "rarr" => Some('→'),
                    "uarr" => Some('↑'),
                    "darr" => Some('↓'),
                    _ => None,
                },
            };
            character.map_or_else(|| c[0].to_string(), String::from)
        })
        .into_owned()
}

/// The text with a span blanked byte for byte and every newline kept, so that an offset and a
/// line number mean the same before and after.
fn blank(text: &str, start: usize, end: usize) -> String {
    let kept: String = text[start..end]
        .chars()
        .flat_map(|c| std::iter::repeat_n(if c == '\n' { c } else { ' ' }, c.len_utf8()))
        .collect();
    format!("{}{kept}{}", &text[..start], &text[end..])
}

/// Every fenced block, and the text with them blanked, so that markup quoted inside a fence
/// is not read a second time.
fn fences(text: &str) -> (Vec<Block>, String) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut blocks = Vec::new();
    let mut rest: Vec<&str> = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let Some(open) = FENCE.captures(lines[at]) else {
            rest.push(lines[at]);
            at += 1;
            continue;
        };
        let end = (at + 1..lines.len())
            .find(|j| {
                FENCE
                    .captures(lines[*j])
                    .is_some_and(|c| c[1] == open[1] && c[2].is_empty())
            })
            .unwrap_or(lines.len());
        blocks.push(Block {
            language: open[2].to_ascii_lowercase(),
            body: lines[at + 1..end].join("\n"),
            line: at + 1,
        });
        let next = (end + 1).min(lines.len());
        rest.resize(next, "");
        at = next;
    }
    (blocks, rest.join("\n"))
}

/// Every `<pre>`, and every `<code>` outside one that spans lines.
fn elements(text: &str) -> Vec<Block> {
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let mut blocks = Vec::new();
    let mut rest = text.to_string();
    for (at, c) in PRE.captures_iter(text).filter_map(|c| Some((c.get(0)?, c))) {
        // <pre><code …> is one block, not two
        let inner = ONLY_CODE.captures(&c[2]);
        let language = declared(&c[1]).or_else(|| inner.as_ref().and_then(|i| declared(&i[1])));
        blocks.push(Block {
            language: language.unwrap_or_default(),
            body: shown(inner.as_ref().map_or(&c[2], |i| &i[2])),
            line: line_of(at.start()),
        });
        rest = blank(&rest, at.start(), at.end());
    }
    for (at, c) in CODE
        .captures_iter(&rest)
        .filter_map(|c| Some((c.get(0)?, c)))
    {
        if c[2].contains('\n') {
            blocks.push(Block {
                language: declared(&c[1]).unwrap_or_default(),
                body: shown(&c[2]),
                line: line_of(at.start()),
            });
        }
    }
    blocks
}

/// Every block of a document, in whichever form its kind is written.
fn blocks(path: &str, text: &str) -> Vec<Block> {
    let extension = Path::new(path).extension().and_then(|e| e.to_str());
    match extension {
        Some("md") => markdown(text),
        // Markdown in source: a doc comment without its marker, or a string's bare lines
        Some("rs" | "js") => markdown(&DOC_COMMENT.replace_all(text, "$1")),
        _ => elements(text),
    }
}

fn markdown(text: &str) -> Vec<Block> {
    let (mut found, rest) = fences(text);
    found.extend(elements(&rest));
    found
}

/// Whether every glyph sits in an entry's indentation and no arrow is drawn.
fn is_listing(body: &str) -> bool {
    let margin = |c: char| " \t│├└─━┃┣┗".contains(c);
    !FLOW.is_match(body)
        && body
            .lines()
            .all(|l| !BOX.is_match(l.trim_start_matches(margin)))
}

fn is_drawn(block: &Block) -> bool {
    if block.language == "mermaid" || LITERAL.contains(&block.language.as_str()) {
        return false;
    }
    // a quoted comment contributes no arrow, and an annotation of a listing is prose
    let body = COMMENT.replace_all(&block.body, "");
    if PLUS.is_match(&body) {
        return true;
    }
    if TREE.is_match(&body) && is_listing(&ANNOTATION.replace_all(&body, "")) {
        return false;
    }
    BOX.is_match(&body) || FLOW.is_match(&body)
}

/// Every relationship the text of `path` draws in characters.
pub fn find(path: &str, text: &str) -> Vec<Drawing> {
    let mut found: Vec<Drawing> = blocks(path, text)
        .into_iter()
        .filter(is_drawn)
        .map(|b| Drawing {
            path: path.into(),
            line: b.line,
            first: b
                .body
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map_or_else(String::new, |l| l.chars().take(70).collect()),
            language: if b.language.is_empty() {
                "text".into()
            } else {
                b.language
            },
        })
        .collect();
    canonical(&mut found);
    found
}

/// Whether `path` lies in a published tree and is a file a block can be written in there.
fn is_published(path: &str) -> bool {
    TREES.iter().any(|(tree, extensions)| {
        path.strip_prefix(tree).is_some_and(|p| p.starts_with('/'))
            && extensions
                .iter()
                .any(|e| Path::new(path).extension().is_some_and(|x| x == *e))
    })
}

fn read(root: &Path) -> Result<(usize, Vec<Drawing>), String> {
    let trees: Vec<&str> = TREES.iter().map(|(tree, _)| *tree).collect();
    let mut documents = 0;
    let mut drawings = Vec::new();
    for path in crate::automation::files(root, &trees)? {
        let full = root.join(&path);
        if !is_published(&path) || !full.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        documents += 1;
        drawings.extend(find(&path, &text));
    }
    Ok((documents, drawings))
}

/// Every relationship typed as text in the published trees of `root`.
pub(crate) fn check(root: &Path) -> DrawnReport {
    let (reason, (documents, drawings)) = match read(root) {
        Ok(found) => (None, found),
        Err(reason) => (Some(reason), (0, Vec::new())),
    };
    DrawnReport {
        measured: reason.is_none(),
        passes: reason.is_none() && drawings.is_empty(),
        reason,
        documents,
        drawings,
        remedy: "draw the relationship as a ```mermaid block; fence literal terminal output as \
                 `console`, or give its HTML block class=\"console\""
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn fenced(language: &str, body: &str) -> String {
        format!("# A page\n\n```{language}\n{body}\n```\n")
    }

    #[test]
    fn a_relationship_in_characters_is_found_in_every_form() {
        let flow_down = "ONE DECLARATION\n        ↓\nREGISTRY";
        let down = "┌────┐\n│ a  │\n└─┬──┘\n  ▼\n┌────┐\n│ b  │\n└────┘";
        let margin = "executor ──┬── MCP\n           ├── UI\n           └── Cockpit";
        let plus = "+--------+\n| thing  |\n+--------+";
        for body in ["intent  -->  plan", flow_down, down, margin, plus] {
            let found = find("docs/A.md", &fenced("", body));
            assert_eq!(found.len(), 1, "{body}");
            assert_eq!((found[0].line, found[0].language.as_str()), (3, "text"));
        }
        for (path, text) in [
            (
                "site/templates/a.html",
                "<p>\n<pre class=\"[&>li]:mt-2 p-5\"><code>VERIFY ──┐\n  ↓   │</code></pre>",
            ),
            (
                "site/content-src/a.md",
                "\n<pre><code>intent --&gt; plan &#8594; &#x2192; &rarr; &what; do</code></pre>",
            ),
            ("handbook/a.tmpl", "\n<code>a → b\nb → c</code>"),
            (
                "share/ui/a.js",
                "\nconst HELP = '<pre>request ──▶ router</pre>';",
            ),
        ] {
            let found = find(path, text);
            assert_eq!(found.len(), 1, "{path}");
            assert_eq!(found[0].line, 2, "{path}");
        }
        let source = "//! A screen.\n//!\n//! ```text\n//!   a ──▶ b\n//! ```\n";
        assert_eq!(find("apps/majordomus-cli/src/ui/a.rs", source)[0].line, 3);
        let string = "const HELP: &str = r#\"\n```\na ──▶ b\n```\n\"#;\n";
        assert_eq!(find("apps/majordomus-cli/src/ui/a.rs", string)[0].line, 2);
    }

    #[test]
    fn a_block_that_only_looks_like_one_is_left_alone() {
        let tree = "tests/\n├── fixtures/\n│   └── minimal/   # walked start → finish\n└── run.sh";
        let comment = "<!-- generated by `majordomus update` — do not edit -->\n# CLAUDE.md";
        let output = "  minor\n  ──────\n  → 0.6.0";
        for (language, body) in [
            ("mermaid", "flowchart LR\n  a --> b"),
            ("console", output),
            ("text", tree),
            ("markdown", comment),
            ("html", "<pre><code>VERIFY ──┐\n  ↓</code></pre>"),
        ] {
            assert_eq!(find("docs/A.md", &fenced(language, body)), vec![], "{body}");
        }
        for element in [
            format!("<pre class=\"console m-0\"><code>{output}</code></pre>"),
            format!("<pre class=\"m-0 p-4\"><code>{tree}</code></pre>"),
            "<pre class='mermaid'>flowchart LR\n a --&gt; b</pre>".into(),
            "<pre class=\"src\" data-lang=\"mermaid\">flowchart LR\n a --&gt; b</pre>".into(),
            "<pre><code class=\"language-bash\"># a --&gt; b</code></pre>".into(),
            "<p>Inline <code>a → b</code> is a word.</p>".into(),
        ] {
            assert_eq!(find("site/templates/a.html", &element), vec![], "{element}");
        }
    }

    #[test]
    fn one_drawing_is_found_once_and_a_later_one_keeps_its_line() {
        let twice = fenced("text", "<pre><code>a ──▶ b</code></pre>");
        assert_eq!(find("docs/A.md", &twice).len(), 1);
        let two = "<pre>é → b</pre>\n<pre>c → d</pre>\n<code>e →\nf</code>\n";
        let lines: Vec<_> = find("site/templates/a.html", two)
            .iter()
            .map(|d| d.line)
            .collect();
        assert_eq!(lines, [1, 2, 3]);
        // a fence nobody closed runs to the end
        assert_eq!(find("docs/A.md", "```\na --> b").len(), 1);
    }

    #[test]
    fn the_published_trees_are_read_and_no_other() {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        let unread = check(root);
        assert!(!unread.measured && !unread.passes && unread.reason.is_some());
        let git = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status();
        assert!(git.expect("git").success());
        let write = |path: &str| {
            let full = root.join(path);
            std::fs::create_dir_all(full.parent().expect("a parent")).expect("directories");
            std::fs::write(full, fenced("", "a --> b")).expect("a file");
        };
        for path in [
            "campaigns/pack/README.md",
            "site/content/adrs/a.md",
            "docsy/a.md",
            "docs/a.txt",
        ] {
            write(path);
        }
        let clean = check(root);
        assert!(clean.passes, "{clean:?}");
        assert_eq!(clean.documents, 0);
        let published = [
            ".ai/repo/adrs/a.md",
            ".ai/repo/rules/project/a.md",
            "docs/deep/a.md",
            "handbook/cs/a.md",
            "share/ui/a.md",
            "site/content-src/a.md",
        ];
        published.iter().for_each(|p| write(p));
        let found = check(root);
        let paths: Vec<_> = found.drawings.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, published);
        assert!(!found.passes);
    }

    proptest! {
        /// No text makes the reader fail, whatever it is read as, and a line it names exists.
        #[test]
        fn any_text_is_read_and_every_line_named_exists(
            parts in proptest::collection::vec(
                prop_oneof![
                    Just("```".to_string()), Just("```text".into()), Just("\n".into()),
                    Just("<pre>".into()), Just("</pre>".into()), Just("<code>".into()),
                    Just("</code>".into()), Just("→".into()), Just("&gt;".into()), ".{0,6}",
                ], 0..40),
            extension in prop_oneof![Just("md"), Just("html"), Just("rs")],
        ) {
            let text = parts.concat();
            for drawing in find(&format!("docs/a.{extension}"), &text) {
                prop_assert!((1..=text.split('\n').count()).contains(&drawing.line));
            }
        }

        /// The same words drawn in a mermaid block are never a finding, and in a bare fence
        /// they always are.
        #[test]
        fn mermaid_is_always_the_remedy(a in "[a-z]{1,8}", b in "[a-z]{1,8}") {
            let body = format!("{a} --> {b}");
            prop_assert!(find("docs/a.md", &fenced("mermaid", &body)).is_empty());
            prop_assert_eq!(find("docs/a.md", &fenced("", &body)).len(), 1);
        }
    }
}
