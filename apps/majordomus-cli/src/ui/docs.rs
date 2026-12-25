//! Documentation: what the product does and where it is written down. Read from
//! `objects.list` (the product features and the documents of the layer) and `web.surfaces`
//! (where each surface is served or published).
//!
//! A document is named by its path, which is where it lives; the published site renders the
//! same files, and the surface that serves them is listed beside them.

use serde_json::{json, Value};

use crate::capability::Context;
use crate::cockpit::html::{el, El};
use crate::web::markdown;

use super::dashboard::ROWS;
use super::shell::View;
use super::source::{ask_all, ask_input, Source};
use super::view::{
    code_link, hero, kpi, kpi_count, link, list, more, nothing, object, object_or, panel, table,
    text, unanswered, value, wide,
};

/// The route of the screen.
pub const ROUTE: &str = "/ui/docs";

const FEATURES: Source = Source::with("objects.list", r#"{"kind":"feature"}"#);
const DOCUMENTS: Source = Source::with("objects.list", r#"{"kind":"document"}"#);
const SURFACES: Source = Source::of("web.surfaces");

/// Where the document at `path` is read.
pub fn href(path: &str) -> String {
    format!(
        "{ROUTE}?document={}#document",
        crate::http::router::percent_encode(path)
    )
}

/// The document the address picks, drawn as a document: its links lead to the documents they
/// name, its code is highlighted and its diagrams are drawn. A path no document of the
/// repository has is said, never guessed at.
fn reader(ctx: &Context, path: &str, documents: &[Value]) -> El {
    let held = documents.iter().find(|d| text(d, "path") == path);
    let Some(held) = held else {
        return panel(
            "Document",
            "What the address asks for.",
            nothing(&format!("The repository holds no document at {path}.")),
            &[],
        )
        .attr("id", "document");
    };
    let uri = text(held, "uri");
    let read = ask_input(ctx, "objects.get", json!({ "uri": uri }));
    let body = unanswered(&read).unwrap_or_else(|| {
        let content = read.ok().map(|a| text(a, "content")).unwrap_or_default();
        let resolve = |to: &str| {
            documents
                .iter()
                .any(|d| text(d, "path") == to)
                .then(|| href(to))
        };
        markdown::document(
            &content,
            &markdown::Page {
                path,
                top: 3,
                resolve: &resolve,
            },
        )
    });
    panel(
        &text(held, "title"),
        path,
        el("div")
            .class("mj-blocks")
            .child(
                el("p")
                    .class("mj-ui-badges")
                    .child(object(&uri, "Technical view"))
                    .child(link(ROUTE, "Close")),
            )
            .child(body),
        &[&read],
    )
    .attr("id", "document")
}

/// The Documentation screen.
pub fn screen(ctx: &Context, query: &[(String, String)]) -> View {
    let answers = ask_all(ctx, &[FEATURES, DOCUMENTS, SURFACES]);
    let (features, documents, surfaces) = (
        &answers[&FEATURES],
        &answers[&DOCUMENTS],
        &answers[&SURFACES],
    );

    let top = hero(
        "book",
        "cyan",
        "Documentation",
        "What the product does, and where it is written down.",
        "Every product feature as the layer declares it, every document of the repository, and every surface that serves or publishes them.",
        vec![
            kpi("Features", &features.read("/count")),
            kpi("Documents", &documents.read("/count")),
            kpi_count("Surfaces", &surfaces.read("/surfaces")),
        ],
    );

    let feature_list = unanswered(features).unwrap_or_else(|| {
        el("ul")
            .class("mj-ui-cards")
            .children(list(features, "/objects").iter().map(|f| {
                // a feature objects.list names is an object of the index: its technical view
                let identity = text(f, "identity");
                el("li")
                    .class("mj-ui-card")
                    .attr("id", format!("feature-{}", super::view::anchor(&identity)))
                    .child(object_or(&text(f, "uri"), &identity).class("mj-ui-card-kicker"))
                    .child(
                        el("strong")
                            .class("mj-ui-card-title")
                            .nodes(super::prose::label(&value(f, "title"))),
                    )
                    .child(
                        el("span")
                            .class("mj-ui-card-text")
                            .nodes(super::prose::label(&value(f, "description"))),
                    )
            }))
    });

    let documents_body = unanswered(documents).unwrap_or_else(|| {
        let under_docs: Vec<Value> = list(documents, "/objects")
            .into_iter()
            .filter(|d| text(d, "path").starts_with("docs/"))
            .collect();
        let rows = under_docs
            .iter()
            .take(ROWS * 6)
            .map(|d| {
                // a document is read here; its technical view is a link in the reader
                el("tr")
                    .child(el("td").child(super::prose::title(&value(d, "title"))))
                    .child(el("td").child(code_link(href(&text(d, "path")), text(d, "path"))))
            })
            .collect::<Vec<_>>();
        el("div")
            .child(table(
                &["Document", "Where it lives"],
                rows,
                "The repository holds no document under docs/.",
            ))
            .children(more(
                (ROWS * 6).min(under_docs.len()),
                under_docs.len(),
                None,
            ))
    });

    let surfaces_body = unanswered(surfaces).unwrap_or_else(|| {
        let rows = list(surfaces, "/surfaces")
            .iter()
            .filter(|s| text(s, "visibility") == "public")
            .map(|s| {
                let mount = text(s, "mount");
                el("tr")
                    .child(
                        el("td").child(
                            el("a")
                                .class("mj-ui-link")
                                .attr("href", mount.clone())
                                .text(text(s, "title")),
                        ),
                    )
                    .child(el("td").class("mj-ui-mono").text(mount))
                    .child(el("td").class("mj-muted").text(value(s, "availability")))
            })
            .collect::<Vec<_>>();
        table(
            &["Surface", "Mount", "Where"],
            rows,
            "No public surface is declared.",
        )
    });

    let picked = query
        .iter()
        .find(|(k, v)| k == "document" && !v.trim().is_empty())
        .map(|(_, path)| reader(ctx, path.trim(), &list(documents, "/objects")));

    let grid = el("div")
        .class("mj-panels")
        .children(picked.map(wide))
        .child(wide(panel(
            "What the product does",
            "Each feature as one file of the layer declares it.",
            feature_list,
            &[features],
        )))
        .child(panel(
            "Documents",
            "The project's documents under docs/, by title.",
            documents_body,
            &[documents],
        ))
        .child(panel(
            "Surfaces",
            "Every public surface of the topology and where it is served.",
            surfaces_body,
            &[surfaces],
        ));

    View::new(
        "Documentation",
        el("div").class("mj-blocks").child(top).child(grid),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::deployments::tests::furnished;

    /// Every feature the layer declares is a card with its identity and its title, as the
    /// one file that declares it says.
    #[test]
    fn every_declared_feature_is_a_card() {
        let repo = furnished();
        let ctx = repo.context().expect("a context");
        let html = screen(&ctx, &[]).main.render();
        assert!(html.contains("mj-ui-card"), "{html}");
        assert!(html.contains(">synthetic<"), "{html}");
        assert!(html.contains("A synthetic feature"), "{html}");
        assert!(
            !html.contains("objects.list could not answer"),
            "the furnished repository has the kind: {html}"
        );
    }

    /// A feature leads to its technical view by the URI the index gives it, and a document is
    /// read on this screen.
    #[test]
    fn a_feature_and_a_document_lead_to_where_they_are_read() {
        let repo = furnished();
        let ctx = repo.context().expect("a context");
        let html = screen(&ctx, &[]).main.render();
        assert!(html.contains("id=\"feature-synthetic\""), "{html}");
        assert!(
            html.contains("href=\"/cockpit/object?uri=majordomus%3A%2F%2Ffeature%2Fsynthetic\""),
            "{html}"
        );
        assert!(html.contains("href=\"/ui/docs?document=docs%2F"), "{html}");
        assert!(
            !html.contains("id=\"document\""),
            "nothing is picked: {html}"
        );
    }

    #[test]
    fn a_picked_document_is_drawn_as_a_document() {
        let repo = furnished();
        let ctx = repo.context().expect("a context");
        let read = |path: &str| {
            screen(&ctx, &[("document".into(), path.into())])
                .main
                .render()
        };
        let html = read("docs/DOC_0.md");
        assert!(html.contains("class=\"mj-doc\""), "{html}");
        assert!(html.contains(">Technical view</a>"), "{html}");
        assert!(html.contains("href=\"/ui/docs\">Close</a>"), "{html}");
        let missing = read("docs/<b>NONE</b>.md");
        assert!(
            missing.contains("The repository holds no document at docs/&lt;b&gt;NONE"),
            "{missing}"
        );
    }
}
