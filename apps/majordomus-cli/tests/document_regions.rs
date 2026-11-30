//! Document regions (I4263): a Markdown file the policy gives a region is written by
//! `generate regions`, the rest of the file is left as its author wrote it, and
//! `generate --check` refuses a region that no longer says what its generator would.

mod common;

use common::{run_in, Fixture};
use majordomus_cli::generate::{self, Target};

const DOCUMENTS: &str = "
documents:
  site_url: https://example.org
  badges: true
  routes:
    - kind: rules
      path: /rules/
    - kind: profiles
      path: /profiles/
    - kind: milestone
      path: /plan/{id}/
  regions:
    - target: README.md
      region: glance
      generator: glance
    - target: README.md
      region: plan
      generator: plan-status
    - target: README.md
      region: profiles
      generator: profiles
";

fn declare(f: &Fixture, documents: &str) {
    let policy = std::fs::read_to_string(f.path(".ai/repo/policy.yaml")).unwrap();
    f.write(".ai/repo/policy.yaml", &format!("{policy}{documents}"));
}

fn app(f: &Fixture) -> majordomus_cli::app::App {
    let args = majordomus_cli::cli::RepoArgs {
        repo: Some(f.root()),
        share: Some(common::dist_share()),
        ..Default::default()
    };
    majordomus_cli::app::App::load(&args).expect("app loads")
}

#[test]
fn a_declared_region_is_planned_into_its_document_with_the_glance_beside_it() {
    let f = Fixture::new();
    declare(&f, DOCUMENTS);
    let artifacts = generate::plan(&app(&f), &[Target::Regions]).expect("a plan");
    let paths: Vec<&str> = artifacts.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "README.md",
            "docs/generated/glance.json",
            "docs/generated/glance.yaml"
        ]
    );
    let readme = &artifacts[0].content;
    assert!(
        readme.starts_with("# Fixture\n\nRead AGENTS.md.\n"),
        "{readme}"
    );
    for region in ["glance", "plan", "profiles"] {
        assert!(readme.contains(&format!("<!-- majordomus:end region={region} -->")));
    }
    assert!(readme.contains(
        "https://img.shields.io/endpoint?url=https%3A%2F%2Fexample.org%2Fbadges%2Frules.json"
    ));
    assert!(readme.contains("**Active milestone:** ["), "{readme}");
    assert!(
        readme.contains("(https://example.org/profiles/)"),
        "{readme}"
    );
    let glance: serde_json::Value = serde_json::from_str(&artifacts[1].content).unwrap();
    assert_eq!(glance["schema"], "majordomus/glance/v1");
    let rules = glance["facts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "rules")
        .unwrap();
    assert_eq!(rules["value"], "1", "the fixture holds one rule");
    assert_eq!(rules["href"], "https://example.org/rules/");
    // and the whole plan is what the command's verifier accepts
    assert_eq!(
        generate::violations(
            &artifacts,
            &generate::GeneratedSchemas::load(&common::dist_share().join("schemas/generated"))
                .expect("the contracts of the generated documents load")
        ),
        Vec::new()
    );
}

#[test]
fn a_policy_that_declares_no_region_plans_nothing() {
    let f = Fixture::new();
    assert!(generate::plan(&app(&f), &[Target::Regions])
        .unwrap()
        .is_empty());
    // regions without badges: the documents, and no glance document
    declare(
        &f,
        "\ndocuments:\n  regions:\n    - target: docs/STATUS.md\n      region: plan\n      generator: plan-status\n",
    );
    let artifacts = generate::plan(&app(&f), &[Target::Regions]).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].path, "docs/STATUS.md");
    assert!(
        artifacts[0].content.contains("(.ai/repo/project/)"),
        "no site: repository links"
    );
}

#[test]
fn generate_writes_the_regions_and_check_refuses_an_edited_one() {
    let f = Fixture::new();
    declare(&f, DOCUMENTS);
    let (code, out, err) = run_in(&f.root(), &["generate", "--check", "regions"], "");
    assert_eq!(code, 10, "a region not yet written is stale: {err}");
    // every declared region is named first, with where it stands
    assert!(
        out.starts_with("region missing README.md glance\nregion missing README.md plan\n"),
        "{out}"
    );
    let (code, out, err) = run_in(&f.root(), &["generate", "regions"], "");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("README.md"), "{out}");
    let (code, _, err) = run_in(&f.root(), &["generate", "--check", "regions"], "");
    assert_eq!(code, 0, "{err}");

    // the author's text outside a region is the author's
    let readme = std::fs::read_to_string(f.path("README.md")).unwrap();
    f.write(
        "README.md",
        &readme.replace("Read AGENTS.md.", "Read AGENTS.md first."),
    );
    let (code, _, err) = run_in(&f.root(), &["generate", "--check", "regions"], "");
    assert_eq!(code, 0, "{err}");

    // an edit inside one is drift, and generate puts it back
    let readme = std::fs::read_to_string(f.path("README.md")).unwrap();
    f.write("README.md", &readme.replace("| profile |", "| PROFILE |"));
    let (code, out, err) = run_in(&f.root(), &["generate", "--check", "regions"], "");
    assert_eq!(code, 10, "{err}");
    assert!(err.contains("README.md"), "{err}");
    assert!(out.contains("region edited README.md profiles\n"), "{out}");
    let (code, _, _) = run_in(&f.root(), &["generate", "regions"], "");
    assert_eq!(code, 0);
    let back = std::fs::read_to_string(f.path("README.md")).unwrap();
    assert!(back.contains("| profile |") && back.contains("Read AGENTS.md first."));
}

#[test]
fn a_malformed_region_is_named_before_the_plan_is_refused() {
    let f = Fixture::new();
    declare(&f, DOCUMENTS);
    f.write(
        "README.md",
        "# Fixture\n\n<!-- majordomus:end region=plan -->\n",
    );
    let (code, out, err) = run_in(&f.root(), &["generate", "--check", "regions"], "");
    assert_ne!(code, 0, "{err}");
    assert!(out.contains("region malformed README.md plan\n"), "{out}");
    assert!(err.contains("malformed"), "{err}");
    // a route of a kind no generator links is a refusal of the policy, not a dead link
    let g = Fixture::new();
    declare(
        &g,
        "\ndocuments:\n  site_url: https://e.org\n  routes:\n    - kind: wiki\n      path: /w/\n  regions:\n    - target: R.md\n      region: a\n      generator: glance\n",
    );
    let refused = generate::plan(&app(&g), &[Target::Regions])
        .unwrap_err()
        .to_string();
    assert!(refused.contains("kind 'wiki'"), "{refused}");
}
