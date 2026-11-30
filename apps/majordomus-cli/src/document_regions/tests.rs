use super::*;

use crate::git::GitState;
use crate::index::{RepositoryInfo, State};
use crate::model::{Object, Provenance as ObjectProvenance};

fn object(kind: &str, id: &str, path: &str, metadata: Value) -> Object {
    Object {
        kind: kind.into(),
        identity: id.into(),
        uri: format!("majordomus://{kind}/{id}"),
        title: None,
        description: None,
        metadata,
        body: String::new(),
        content: String::new(),
        media_type: "application/yaml",
        provenance: ObjectProvenance {
            path: path.into(),
            directory: ".ai/repo".into(),
            source_class: kind.into(),
            section: None,
            bytes: 0,
            member: None,
        },
    }
}

fn index(objects: Vec<Object>) -> Index {
    Index {
        repository: RepositoryInfo {
            root: "/nonexistent/document-regions".into(),
            layer_schema: "ai-repository/v1".into(),
            sections: Default::default(),
            git: GitState::Unavailable {
                reason: "unit test".into(),
            },
            discovery: "filesystem".into(),
            source_classes: vec![],
            kind_sources: vec![],
            scope_origin: crate::scope::Origin::Distribution,
            scope_path: String::new(),
            observed: Default::default(),
        },
        objects,
        diagnostics: vec![],
        state: State::Ok,
        fingerprint: String::new(),
        scoped: Default::default(),
        distribution: None,
        providers: Default::default(),
        share: None,
    }
}

fn issue(id: &str) -> Object {
    object(
        "issue",
        id,
        &format!(".ai/repo/project/issues/{id}.yaml"),
        json!({
            "id": id, "milestone": "first-light", "title": "t", "priority": "p1",
            "acceptance_criteria": ["it works"], "validation": ["true"],
        }),
    )
}

/// A layer with one of everything the generators count, and a plan derived from it in which
/// one issue is DONE, one CANCELLED and one READY.
fn layer() -> (Index, Plan) {
    let ix = index(vec![
        object(
            "milestone",
            "first-light",
            ".ai/repo/project/milestones/first-light.yaml",
            json!({"id": "first-light", "title": "First   light", "order": 0,
                   "outcome": "the lamp\nis lit"}),
        ),
        issue("I0001"),
        issue("I0002"),
        issue("I0003"),
        object(
            "rule",
            "project.a",
            ".ai/repo/rules/project/a.v1.md",
            json!({}),
        ),
        object(
            "rule",
            "project.b",
            ".ai/repo/rules/project/b.v1.md",
            json!({}),
        ),
        object("adr", "0001", ".ai/repo/adrs/0001-x.md", json!({})),
        object(
            "skill",
            "implement",
            ".ai/repo/skills/implement/SKILL.md",
            json!({}),
        ),
        object("test", "test/cases/1_a.sh", "test/cases/1_a.sh", json!({})),
        object(
            "release-record",
            "v1.1.0",
            ".ai/repo/releases/v1.1.0.yaml",
            json!({"published_at": "2026-02-01T00:00:00Z"}),
        ),
        object(
            "release-record",
            "v1.10.0",
            ".ai/repo/releases/v1.10.0.yaml",
            json!({"published_at": "2026-01-01T00:00:00Z"}),
        ),
        object(
            "profile",
            "debugging",
            ".ai/repo/profiles/debugging.yaml",
            json!({"description": "find and\nfix", "capability": "strong", "effort": "high",
                   "effort_escalation": {"to": "xhigh"}, "verbosity": "concise",
                   "context": {"task": true, "failing_output": true, "architecture_notes": false},
                   "verification": {"verify_command_required": true},
                   "checkpoint_interval": "15m"}),
        ),
        object(
            "profile",
            "routine",
            ".ai/repo/profiles/routine.yaml",
            json!({"capability": "fast", "effort": "low"}),
        ),
    ]);
    let mut plan = Plan::build(&ix);
    plan.issues[0].status = "DONE".into();
    plan.issues[1].status = "CANCELLED".into();
    (ix, plan)
}

fn share_with(commands: &str, usage: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("share")).unwrap();
    std::fs::write(dir.path().join("share/commands.yaml"), commands).unwrap();
    if let Some(usage) = usage {
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        std::fs::write(dir.path().join("bin/majordomus"), usage).unwrap();
    }
    dir
}

const COMMANDS: &str = "version: 1\ncommands:\n  - id: init\n    summary: Create the layer | once.\n    visibility: public\n    class: generated-output-mutating\n    exit_codes: [0, 2, 10]\n  - id: hidden\n    summary: Never listed.\n    visibility: internal\n  - id: watch\n    summary: What drifted?\n";
const USAGE: &str = "#!/bin/sh\ncat <<EOF\nexit codes: 0 ok · 2 usage · x junk · 11\n            10 contract unmet\n   not a code\nEOF\n";

/// The routes this repository's own policy declares, for a site of the same layout.
fn routes() -> &'static [DocumentRoute] {
    static ROUTES: std::sync::OnceLock<Vec<DocumentRoute>> = std::sync::OnceLock::new();
    ROUTES.get_or_init(|| {
        [
            ("release", "/changelog/"),
            ("rules", "/rules/"),
            ("adrs", "/adrs/"),
            ("skills", "/skills/"),
            ("plan", "/plan/"),
            ("milestone", "/plan/{id}/"),
            ("cases", "/evidence/"),
            ("profiles", "/profiles/"),
        ]
        .iter()
        .map(|(k, p)| DocumentRoute {
            kind: (*k).into(),
            path: (*p).into(),
        })
        .collect()
    })
}

/// With a site: this repository's routes on it, and the tool's pages on the tool's own site.
/// Without one: repository paths, and no tool page.
fn inputs<'a>(ix: &'a Index, plan: &'a Plan, share: &'a Path, site: Option<&'a str>) -> Inputs<'a> {
    Inputs {
        index: ix,
        plan,
        builtin_capabilities: 7,
        share,
        links: Links::new(
            site,
            if site.is_some() { routes() } else { &[] },
            site.map(|_| "https://tool.example/"),
        ),
        badges: None,
    }
}

// ---------------------------------------------------------------- markers

#[test]
fn a_region_is_appended_then_replaced_in_place_and_nothing_else_moves() {
    let host = "# Mine\n\nprose\n";
    let once = splice(host, "glance", "glance", "a\n").unwrap();
    assert!(once.starts_with(
        "# Mine\n\nprose\n\n<!-- majordomus:begin region=glance generator=glance content="
    ));
    assert!(once.ends_with("\n\na\n\n<!-- majordomus:end region=glance -->\n"));
    assert_eq!(extract(&once, "glance").unwrap().unwrap(), "\na\n\n");
    // the marker's hash is the hash of exactly that body
    assert!(once.contains(&sha256_hex("\na\n\n")[..16]));

    let edited = once.replace("# Mine", "# Mine, edited");
    let twice = splice(&format!("{edited}tail\n"), "glance", "glance", "b\n\n").unwrap();
    assert!(twice.starts_with("# Mine, edited\n"));
    assert!(twice.contains("\n\nb\n\n<!-- majordomus:end region=glance -->\ntail\n"));
    assert!(!twice.contains("\na\n"));
    // idempotent
    assert_eq!(splice(&twice, "glance", "glance", "b\n").unwrap(), twice);
}

#[test]
fn appending_separates_the_region_from_what_precedes_it() {
    let r = |host: &str| splice(host, "r", "g", "x").unwrap();
    assert!(r("").starts_with(BEGIN));
    assert!(r("a").starts_with("a\n\n<!--"));
    assert!(r("a\n").starts_with("a\n\n<!--"));
    assert!(r("a\n\n").starts_with("a\n\n<!--"));
}

#[test]
fn a_host_without_a_final_newline_keeps_it_that_way() {
    let host = format!(
        "{}\nold\n{}\nlast",
        begin_marker("r", "g", "old\n"),
        end_marker("r")
    );
    let out = splice(&host, "r", "g", "new").unwrap();
    assert!(out.ends_with("<!-- majordomus:end region=r -->\nlast"));
    let ends_with_region = format!(
        "{}\nold\n{}",
        begin_marker("r", "g", "old\n"),
        end_marker("r")
    );
    assert!(splice(&ends_with_region, "r", "g", "new")
        .unwrap()
        .ends_with("-->\n"));
}

#[test]
fn malformed_markers_are_refused_and_fenced_ones_are_examples() {
    let begin = begin_marker("r", "g", "");
    let end = end_marker("r");
    for host in [
        format!("{begin}\nno end\n"),
        format!("{end}\n{begin}\n"),
        format!("{begin}\n{end}\n{begin}\n{end}\n"),
    ] {
        let e = splice(&host, "r", "g", "x").unwrap_err();
        assert!(e.contains("region 'r' are malformed"), "{e}");
        assert!(extract(&host, "r").is_err());
    }
    // a fenced example is not a region, whichever fence holds it
    let example = format!("```markdown\n{begin}\n{end}\n```\n~~~\n{begin}\n```\n{end}\n~~~\n");
    assert_eq!(extract(&example, "r").unwrap(), None);
    // another region's markers are not this one's
    let other = format!("{}\nx\n{}\n", begin_marker("s", "g", ""), end_marker("s"));
    assert_eq!(extract(&other, "r").unwrap(), None);
    assert!(extract(&other, "s").unwrap().is_some());
}

#[test]
fn marker_recognition_is_exact() {
    assert_eq!(begin_name(&begin_marker("glance", "g", "")), Some("glance"));
    assert_eq!(begin_name("<!-- majordomus:begin region= -->"), None);
    assert_eq!(begin_name("<!-- majordomus:begin region=x"), None);
    assert_eq!(begin_name("<!-- majordomus:begin abc -->"), None);
    assert_eq!(end_name("<!-- majordomus:end region=x -->"), Some("x"));
    assert_eq!(end_name("<!-- majordomus:end region=x y -->"), None);
    assert_eq!(end_name("<!-- majordomus:end region= -->"), None);
    assert_eq!(end_name("<!-- majordomus:end -->"), None);
    // a provider projection's markers are not a document region's, and the other way round
    assert!(!crate::providers::splice_region(
        Some(&format!(
            "{}\nx\n{}\n",
            begin_marker("r", "g", ""),
            end_marker("r")
        )),
        "y\n",
        "ab cd",
    )
    .unwrap()
    .contains("region=r -->\ny"));
}

// ---------------------------------------------------------------- generators

#[test]
fn the_glance_counts_the_layer_and_links_every_figure() {
    let (ix, plan) = layer();
    let dir = tempfile::tempdir().unwrap();
    let i = inputs(&ix, &plan, dir.path(), None);
    let f = facts(&i);
    let value = |id: &str| f.iter().find(|f| f.id == id).unwrap().value.clone();
    assert_eq!(
        value("release"),
        "v1.1.0",
        "the newest by publication, not by text"
    );
    assert_eq!(value("capabilities"), "7");
    assert_eq!(value("rules"), "2");
    assert_eq!(value("adrs"), "1");
    assert_eq!(value("skills"), "1");
    assert_eq!(value("issues-done"), "1");
    assert_eq!(
        value("issues-open"),
        "1",
        "cancelled is neither done nor open"
    );
    assert_eq!(value("cases"), "1");

    let table = render_glance(&i).unwrap();
    assert!(table.starts_with("| what | now |\n|---|---|\n"));
    assert!(table.contains("| rules | [2](.ai/repo/rules/) |"));

    let empty = index(vec![]);
    let none = Plan::build(&empty);
    let i = inputs(&empty, &none, dir.path(), Some("https://example.org/"));
    assert_eq!(facts(&i)[0].value, "unreleased");
    assert!(render_glance(&i)
        .unwrap()
        .contains("| rules | [0](https://example.org/rules/) |"));
}

#[test]
fn with_badges_the_glance_carries_no_figure_and_every_badge_links_its_page() {
    let (ix, plan) = layer();
    let dir = tempfile::tempdir().unwrap();
    let mut i = inputs(&ix, &plan, dir.path(), Some("https://example.org"));
    i.badges = Some("https://example.org");
    let out = render_glance(&i).unwrap();
    assert!(out.starts_with("<p align=\"center\">\n"));
    assert!(out.contains(
        "<a href=\"https://example.org/rules/\"><img alt=\"rules, live\" src=\"https://img.shields.io/endpoint?url=https%3A%2F%2Fexample.org%2Fbadges%2Frules.json\"></a>"
    ));
    assert!(
        !out.contains("v1.1.0"),
        "a figure in the region would change with it"
    );
    assert_eq!(out.matches("<img ").count(), facts(&i).len());
    assert!(
        out.contains("<a href=\"https://tool.example/registry/\"><img alt=\"capabilities, live\"")
    );
    // a figure with no page is a badge without a link, never a link that 404s
    let mut bare = inputs(&ix, &plan, dir.path(), None);
    bare.badges = Some("https://example.org");
    assert!(render_glance(&bare)
        .unwrap()
        .contains("  <img alt=\"capabilities, live\""));

    let doc = glance_document(&i);
    assert_eq!(doc.schema.as_deref(), Some(GLANCE_SCHEMA));
    let facts = doc.value["facts"].as_array().unwrap();
    assert_eq!(facts[0]["id"], "release");
    assert_eq!(facts[0]["value"], "v1.1.0");
    assert_eq!(facts[0]["href"], "https://example.org/changelog/");
}

#[test]
fn the_plan_status_names_the_active_milestone_and_counts_by_status() {
    let (ix, plan) = layer();
    let dir = tempfile::tempdir().unwrap();
    let out = render_plan_status(&inputs(&ix, &plan, dir.path(), None)).unwrap();
    let status = &plan.milestones[0].status;
    assert!(
        out.starts_with("**Active milestone:** [First light](.ai/repo/project/milestones/first-light.yaml) (`first-light`): the lamp is lit\n\n"),
        "{out}"
    );
    assert!(
        out.contains(&format!("| {status} | [1](.ai/repo/project/) |")),
        "{out}"
    );
    let site = render_plan_status(&inputs(&ix, &plan, dir.path(), Some("https://e.org"))).unwrap();
    assert!(site.contains("(https://e.org/plan/first-light/)"));

    let mut idle = plan.clone();
    idle.project.active_milestone = String::new();
    assert!(render_plan_status(&inputs(&ix, &idle, dir.path(), None))
        .unwrap()
        .starts_with("No milestone is active.\n\n"));
    assert_eq!(
        milestone_source(&ix, "elsewhere"),
        ".ai/repo/project/milestones/"
    );

    let empty = index(vec![]);
    let none = Plan::build(&empty);
    assert_eq!(
        render_plan_status(&inputs(&empty, &none, dir.path(), None)).unwrap(),
        "This repository declares no plan.\n"
    );
}

#[test]
fn the_commands_are_the_registrys_public_ones_with_the_usage_texts_contract() {
    let (ix, plan) = layer();
    let dir = share_with(COMMANDS, Some(USAGE));
    let share = dir.path().join("share");
    let out = render_commands(&inputs(&ix, &plan, &share, Some("https://e.org"))).unwrap();
    assert!(out.starts_with("| command | answers | class | exit |\n|---|---|---|---|\n"));
    assert!(out.contains(
        "| [`init`](https://tool.example/commands/init/) | Create the layer \\| once. | generated-output-mutating | 0 / 2 / 10 |"
    ));
    assert!(
        out.contains("| [`watch`](https://tool.example/commands/watch/) | What drifted? | - |  |")
    );
    assert!(!out.contains("hidden"));
    assert!(out.ends_with(
        "\nExit codes are a contract: `0` ok, `2` usage, `10` contract unmet. There is no \"warn and continue\".\n"
    ));

    // no usage text beside the data directory: the table alone
    let bare = share_with(COMMANDS, None);
    let out = render_commands(&inputs(&ix, &plan, &bare.path().join("share"), None)).unwrap();
    assert!(!out.contains("Exit codes"));
    assert!(
        out.contains("| `init` | Create"),
        "no tool site: the name, unlinked"
    );
    let no_line = share_with(COMMANDS, Some("#!/bin/sh\necho hi\n"));
    assert!(exit_contract(&no_line.path().join("share")).is_empty());
    assert!(exit_contract(Path::new("/")).is_empty());

    // a registry that is absent or unreadable is said, not skipped
    let missing = tempfile::tempdir().unwrap();
    let e = render_commands(&inputs(&ix, &plan, missing.path(), None)).unwrap_err();
    assert!(e.contains("could not be read"), "{e}");
    let broken = share_with("commands: [\n", None);
    let e = render_commands(&inputs(&ix, &plan, &broken.path().join("share"), None)).unwrap_err();
    assert!(e.contains("could not be parsed"), "{e}");
}

#[test]
fn the_profiles_table_reads_every_profile() {
    let (ix, plan) = layer();
    let dir = tempfile::tempdir().unwrap();
    let out = render_profiles(&inputs(&ix, &plan, dir.path(), None)).unwrap();
    assert!(out.contains(
        "| [`debugging`](.ai/repo/profiles/debugging.yaml) | find and fix | strong | high → xhigh | concise | task, failing output | verify command required | 15m |"
    ), "{out}");
    assert!(
        out.contains(
            "| [`routine`](.ai/repo/profiles/routine.yaml) | - | fast | low | - | - | - | - |"
        ),
        "{out}"
    );
    let site = render_profiles(&inputs(&ix, &plan, dir.path(), Some("https://e.org"))).unwrap();
    assert!(site.contains("(https://e.org/profiles/)"));
}

#[test]
fn every_generator_is_listed_once_and_found_by_its_name() {
    let (ix, plan) = layer();
    let dir = tempfile::tempdir().unwrap();
    let list = render_generators(&inputs(&ix, &plan, dir.path(), None)).unwrap();
    for g in GENERATORS {
        assert_eq!(generator(g.name).map(|f| f.name), Some(g.name));
        assert_eq!(list.matches(&format!("| `{}` |", g.name)).count(), 1);
    }
    assert!(generator("nonsense").is_none());
}

// ---------------------------------------------------------------- the projection

fn region(target: &str, name: &str, generator: &str) -> DocumentRegion {
    DocumentRegion {
        target: target.into(),
        region: name.into(),
        generator: generator.into(),
    }
}

#[test]
fn render_all_writes_one_artifact_per_target_with_every_region() {
    let (ix, plan) = layer();
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("README.md"), "# R\n").unwrap();
    let share = tempfile::tempdir().unwrap();
    let i = inputs(&ix, &plan, share.path(), None);
    let out = render_all(
        root.path(),
        &[
            region("README.md", "glance", "glance"),
            region("docs/NEW.md", "gens", "region-generators"),
            region("README.md", "plan", "plan-status"),
        ],
        &["AGENTS.md"],
        &i,
    )
    .unwrap();
    let paths: Vec<&str> = out.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(
        paths,
        ["README.md", "docs/NEW.md"],
        "declaration order, one per target"
    );
    assert_eq!(out[0].document, "regions/README.md");
    let readme = &out[0].content;
    assert!(readme.starts_with("# R\n"));
    assert!(readme.find("region=glance").unwrap() < readme.find("region=plan").unwrap());
    assert!(
        out[1].content.starts_with(BEGIN),
        "an absent document is created"
    );
}

#[test]
fn render_all_refuses_what_it_cannot_write() {
    let (ix, plan) = layer();
    let root = tempfile::tempdir().unwrap();
    let share = tempfile::tempdir().unwrap();
    let i = inputs(&ix, &plan, share.path(), None);
    let refusal = |regions: &[DocumentRegion]| {
        render_all(root.path(), regions, &["AGENTS.md"], &i)
            .unwrap_err()
            .to_string()
    };
    assert!(refusal(&[region("../x.md", "a", "glance")]).contains("inside the repository"));
    assert!(refusal(&[region("AGENTS.md", "a", "glance")]).contains("provider projection"));
    assert!(refusal(&[region("R.md", "two words", "glance")]).contains("one word"));
    assert!(refusal(&[region("R.md", "", "glance")]).contains("one word"));
    assert!(
        refusal(&[region("R.md", "a", "glance"), region("R.md", "a", "glance")])
            .contains("declared twice")
    );
    let unknown = refusal(&[region("R.md", "a", "nonsense")]);
    assert!(
        unknown.contains("generator 'nonsense'") && unknown.contains("plan-status"),
        "{unknown}"
    );
    assert!(refusal(&[region("R.md", "a", "commands")]).contains("region 'a': "));
    std::fs::write(
        root.path().join("B.md"),
        format!("{}\n", begin_marker("a", "glance", "")),
    )
    .unwrap();
    assert!(refusal(&[region("B.md", "a", "glance")]).contains("malformed"));
    // a target that cannot be read as text is an error, not an empty document
    std::fs::create_dir_all(root.path().join("D.md")).unwrap();
    assert!(render_all(root.path(), &[region("D.md", "a", "glance")], &[], &i).is_err());
}

#[test]
fn links_go_to_the_site_or_to_the_repository() {
    let site = Links::new(Some("https://e.org/"), routes(), Some("https://t.org/"));
    assert_eq!(site.repo("milestone", "m1", "x"), "https://e.org/plan/m1/");
    assert_eq!(
        site.repo("nothing-routed", "m1", "x"),
        "x",
        "an unrouted kind is its source"
    );
    assert_eq!(
        site.tool("/commands/{id}/", "init").as_deref(),
        Some("https://t.org/commands/init/")
    );
    let bare = Links::new(None, routes(), None);
    assert_eq!(
        bare.repo("milestone", "m1", "x"),
        "x",
        "routes without a site route nothing"
    );
    assert_eq!(bare.tool("/registry/", ""), None);
    assert_eq!(linked("a", None), "a");
    assert_eq!(linked("a", Some("b")), "[a](b)");
    assert!(check_routes(routes()).is_ok());
    let bad = [DocumentRoute {
        kind: "wiki".into(),
        path: "/w/".into(),
    }];
    assert!(check_routes(&bad).unwrap_err().contains("kind 'wiki'"));
    assert_eq!(encode("a:b/c?d&e=f"), "a%3Ab%2Fc%3Fd%26e%3Df");
}

// ---------------------------------------------------------------- what the markers say

#[test]
fn a_region_is_judged_from_its_own_document() {
    let fresh = splice("# D\n", "r", "g", "body\n").unwrap();
    assert_eq!(state_of(Some(&fresh), "r", None), RegionState::Ok);
    assert_eq!(state_of(Some(&fresh), "r", Some(&fresh)), RegionState::Ok);
    let moved = splice("# D\n", "r", "g", "other\n").unwrap();
    assert_eq!(
        state_of(Some(&fresh), "r", Some(&moved)),
        RegionState::Stale
    );
    assert_eq!(
        state_of(Some(&fresh.replace("body", "bodY")), "r", None),
        RegionState::Edited
    );
    assert_eq!(state_of(None, "r", None), RegionState::Absent);
    assert_eq!(state_of(Some("# D\n"), "r", None), RegionState::Missing);
    let begin = begin_marker("r", "g", "");
    assert_eq!(
        state_of(Some(&format!("{begin}\n")), "r", None),
        RegionState::Malformed
    );
    // markers seeded as the documentation shows them: not generated yet, never "edited"
    let seeded = format!(
        "{}\n\n{}\n",
        begin.replace(&sha256_hex("")[..16], "0000000000000000"),
        end_marker("r")
    );
    assert_eq!(state_of(Some(&seeded), "r", None), RegionState::Unwritten);
    // a zero hash over text somebody wrote is an edit, and so is a marker without a hash
    let typed = seeded.replace("\n\n<!-- majordomus:end", "\ntyped\n<!-- majordomus:end");
    assert_eq!(state_of(Some(&typed), "r", None), RegionState::Edited);
    let unhashed = fresh.replace("content=", "kontent=");
    assert_eq!(state_of(Some(&unhashed), "r", None), RegionState::Edited);
    // a generator that writes a fenced block is hashed over every line of it
    let fenced = splice("# D\n", "r", "g", "```text\na\n```\n").unwrap();
    assert_eq!(state_of(Some(&fenced), "r", Some(&fenced)), RegionState::Ok);
    let words: Vec<&str> = [
        RegionState::Ok,
        RegionState::Stale,
        RegionState::Edited,
        RegionState::Unwritten,
        RegionState::Missing,
        RegionState::Malformed,
        RegionState::Absent,
    ]
    .iter()
    .map(|s| s.word())
    .collect();
    assert_eq!(
        words,
        [
            "ok",
            "stale",
            "edited",
            "unwritten",
            "missing",
            "malformed",
            "absent"
        ]
    );
}

#[test]
fn states_reads_every_declared_region_under_the_root() {
    let root = tempfile::tempdir().unwrap();
    let written = splice("", "a", "glance", "x\n").unwrap();
    std::fs::write(root.path().join("R.md"), &written).unwrap();
    let artifact = Artifact::verbatim(
        "R.md",
        "regions/R.md",
        ArtifactFormat::Markdown,
        None,
        "t",
        written,
    );
    let got = states(
        root.path(),
        &[
            region("R.md", "a", "glance"),
            region("R.md", "b", "glance"),
            region("N.md", "a", "glance"),
        ],
        &[artifact],
    );
    let words: Vec<(&str, &str, &str)> = got
        .iter()
        .map(|(t, r, s)| (t.as_str(), r.as_str(), s.word()))
        .collect();
    assert_eq!(
        words,
        [
            ("R.md", "a", "ok"),
            ("R.md", "b", "missing"),
            ("N.md", "a", "absent")
        ]
    );
}

#[test]
fn the_sections_and_the_cases_come_from_the_layer() {
    let mut ix = index(vec![object("test", "t", "spec/cases/1.sh", json!({}))]);
    assert_eq!(cases_dir(&ix), "spec/cases/");
    assert_eq!(section(&ix, "rules"), ".ai/repo/rules/");
    ix.repository
        .sections
        .insert("rules".into(), "layer/rules/".into());
    assert_eq!(section(&ix, "rules"), "layer/rules/");
    assert_eq!(cases_dir(&index(vec![])), "test/");
}
