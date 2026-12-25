//! `majordomus python check` as a person and CI run it: this checkout holds exactly the Python
//! its list allows, and one new use is refused by name.

mod common;

use std::path::Path;

/// This repository, two directories above the crate.
fn checkout() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lies in the repository")
}

#[test]
fn this_checkout_holds_exactly_the_python_its_list_allows() {
    let (code, out, err) = common::run_in(checkout(), &["python", "check"], "");
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("python check: clean"), "{out}");
}

#[test]
fn one_new_use_is_refused_with_what_to_do_instead() {
    let f = common::Fixture::new();
    let check = |shape: &str| common::run_in(f.root(), &["python", "check", "--format", shape], "");
    let (code, out, err) = check("text");
    assert_eq!(code, 0, "{out}{err}");

    f.write("scripts/tool", "#!/bin/sh\npython3 -c 'print(1)'\n");
    let (code, out, _) = check("text");
    assert_eq!(code, 10, "{out}");
    assert!(out.contains("FAIL  python.new  scripts/tool"), "{out}");
    assert!(out.contains("typed capability in Rust"), "{out}");

    let (code, out, _) = check("json");
    let answer: serde_json::Value = serde_json::from_str(&out).expect("a document");
    assert_eq!(code, 10);
    assert_eq!(answer["findings"][0]["path"], "scripts/tool");
    assert_eq!(answer["passes"], false);
}
