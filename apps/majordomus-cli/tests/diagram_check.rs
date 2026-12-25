//! `majordomus diagram check` as a person and CI run it: this checkout types no diagram as
//! text, and one that is planted is refused by document and line.

mod common;

use std::path::Path;

#[test]
fn this_checkout_draws_every_diagram() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lies in the repository");
    let (code, out, err) = common::run_in(root, &["diagram", "check"], "");
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("no diagram is typed as text"), "{out}");
}

#[test]
fn a_planted_drawing_is_refused_by_document_and_line() {
    let f = common::Fixture::new();
    f.write(
        "docs/FLOW.md",
        "# A flow\n\n```text\nintent --> plan\n```\n",
    );
    let (code, out, _) = common::run_in(f.root(), &["diagram", "check"], "");
    assert_eq!(code, 10, "{out}");
    assert!(
        out.contains("FAIL  docs/FLOW.md:3  text  intent --> plan"),
        "{out}"
    );
    let json = &["diagram", "check", "--format", "json"];
    let (code, out, _) = common::run_in(f.root(), json, "");
    let answer: serde_json::Value = serde_json::from_str(&out).expect("a document");
    assert_eq!((code, &answer["passes"]), (10, &serde_json::json!(false)));
    assert_eq!(answer["drawings"][0]["line"], 3);
}
