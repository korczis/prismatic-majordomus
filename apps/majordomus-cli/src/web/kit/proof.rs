//! What holds each component, read from the kit's own source as this executable was built from
//! it: the function, what its documentation says, and the tests that run it. Nothing here is
//! typed, so a component without a test says so.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The files that define components, compiled in.
const SOURCES: &[(&str, &str)] = &[
    ("frame.rs", include_str!("frame.rs")),
    ("data.rs", include_str!("data.rs")),
    ("feedback.rs", include_str!("feedback.rs")),
    ("forms.rs", include_str!("forms.rs")),
    ("nav.rs", include_str!("nav.rs")),
];
const TESTS: &str = include_str!("tests.rs");
const PROPERTIES: &str = include_str!("properties.rs");
const DIR: &str = "apps/majordomus-cli/src/web/kit";

/// One component and what proves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KitComponent {
    /// The function's name.
    pub name: String,
    /// What it is, from its documentation.
    pub summary: String,
    /// The repository-relative file that defines it.
    pub path: String,
    /// The line it is defined on.
    pub line: usize,
    /// The tests that call it by name.
    pub tests: Vec<String>,
    /// The property tests that draw every sample, or this component with generated input.
    pub properties: Vec<String>,
    /// The name its benchmark reports under: `cargo bench --bench kit -- <name>`.
    pub benchmark: String,
    /// The sample's markup, exactly as a page carries it.
    pub markup: String,
}

/// Every component the kit defines, in the order its files are read.
pub fn components() -> Vec<KitComponent> {
    let mut all = Vec::new();
    for (file, source) in SOURCES {
        let mut doc: Vec<&str> = Vec::new();
        for (at, line) in source.lines().enumerate() {
            if let Some(words) = line.strip_prefix("///") {
                doc.push(words.trim());
                continue;
            }
            if let Some(name) = component(source, at, line) {
                let sample = super::gallery().iter().find(|s| s.name == name);
                all.push(KitComponent {
                    name: name.to_string(),
                    summary: doc.join(" "),
                    path: format!("{DIR}/{file}"),
                    line: at + 1,
                    tests: naming(TESTS, &[&format!("{name}(")]),
                    properties: properties(name),
                    benchmark: format!("kit/{name}"),
                    markup: sample.map(|s| (s.draw)().render()).unwrap_or_default(),
                });
            }
            doc.clear();
        }
    }
    all
}

/// The name of the public function that starts on `line` when it draws something: its
/// signature, which may span lines, answers an element.
fn component<'a>(source: &str, at: usize, line: &'a str) -> Option<&'a str> {
    let name = line.strip_prefix("pub fn ")?.split('(').next()?;
    let signature: String = source
        .lines()
        .skip(at)
        .scan(false, |ended, l| {
            (!*ended).then(|| {
                *ended = l.ends_with('{');
                l
            })
        })
        .collect();
    let answer = signature.rsplit("->").next().unwrap_or_default();
    answer.contains("El").then_some(name)
}

/// The property tests that hold `name`: those that draw every sample, those that call it, and
/// those that feed generated words to the helper (`given`) that calls it.
fn properties(name: &str) -> Vec<String> {
    let call = format!("{name}(");
    let helper = PROPERTIES
        .split("\nfn given(")
        .nth(1)
        .and_then(|rest| rest.split("\n}").next())
        .is_some_and(|body| calls(body, &call));
    let mut needles = vec!["gallery()", call.as_str()];
    if helper {
        needles.push("given(");
    }
    naming(PROPERTIES, &needles)
}

/// Whether `code` holds `needle` as a whole word.
fn calls(code: &str, needle: &str) -> bool {
    code.match_indices(needle)
        .any(|(at, _)| !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// The `#[test]` functions of `source` whose body holds one of `needles`.
fn naming(source: &str, needles: &[&str]) -> Vec<String> {
    let mut named: Vec<String> = Vec::new();
    let (mut test, mut marked) = ("", false);
    for code in source.lines().map(str::trim_start) {
        if code == "#[test]" {
            marked = true;
        } else if let Some(rest) = code.strip_prefix("fn ") {
            let name = rest.split('(').next().unwrap_or_default();
            test = if std::mem::take(&mut marked) {
                name
            } else {
                ""
            };
        } else if !test.is_empty()
            && named.last().map(String::as_str) != Some(test)
            && needles.iter().any(|needle| calls(code, needle))
        {
            named.push(test.to_string());
        }
    }
    named
}
