//! A document drawn as a document (I2656): headings, prose, a table, highlighted code and a
//! diagram, at one section and at fifty, and the page's viewer put in. The engine that
//! highlights code loads its grammars once per process; the first iteration pays that, the
//! numbers here do not. Numbers are reported, not asserted.

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use majordomus_cli::web::markdown::{document, viewer, Page};

const SECTION: &str = "## A part\n\nWords with **weight**, `code` and [a link](OTHER.md#part).\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() { println!(\"hello\"); }\n```\n\n```mermaid\nflowchart LR\n  a --> b\n```\n\n";

fn benches(c: &mut Criterion) {
    let resolve = |to: &str| Some(format!("/ui/docs?document={to}"));
    let page = Page {
        path: "docs/ONE.md",
        top: 3,
        resolve: &resolve,
    };
    let mut group = c.benchmark_group("document");
    group.sample_size(20);
    for sections in [1usize, 50] {
        let source = format!("# One\n\n{}", SECTION.repeat(sections));
        group.bench_with_input(BenchmarkId::new("draw", sections), &source, |b, source| {
            b.iter(|| document(source, &page).render())
        });
    }
    let html = format!(
        "<html><head></head><body>{}</body></html>",
        document(&SECTION.repeat(50), &page).render()
    );
    group.bench_function("put the viewer in", |b| {
        b.iter(|| {
            viewer(
                &html,
                Some(("/a/diagrams.js".into(), "/a/mermaid.js".into())),
            )
        })
    });
    group.finish();
}

criterion_group!(documents, benches);
criterion_main!(documents);
