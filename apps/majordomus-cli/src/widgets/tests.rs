//! What a widget promises: a declaration that is wrong is named, a script sees only its
//! sources, and every transport answers and draws the same view.

use super::*;
use crate::capability::{builtin, CapabilityRegistry};
use crate::mcp::surface::{Surface, ToolOutcome};
use crate::synthetic::{Shape, SyntheticRepository};

const VALID: &str = "schema: majordomus-widget/v1\nid: a.b\ntitle: T\ndescription: D\nicon: list\nsources:\n  - name: health\n    capability: health.status\n";

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share")
}

fn context() -> (SyntheticRepository, std::sync::Arc<Context>) {
    let repo = SyntheticRepository::new(Shape::default()).expect("a synthetic repository");
    let ctx = repo.context().expect("a context");
    (repo, ctx)
}

#[test]
fn a_declaration_is_refused_by_what_is_wrong_with_it() {
    assert_eq!(declaration(VALID, "a.b.yaml").expect("valid").id, "a.b");
    let refused = |text: &str, file: &str| declaration(text, file).expect_err("refused");
    assert!(refused(VALID, "other.yaml").contains("not its file name"));
    assert!(refused(&VALID.replace("/v1", "/v9"), "a.b.yaml").contains("majordomus-widget/v9"));
    assert!(refused(&format!("{VALID}colour: red\n"), "a.b.yaml").contains("colour"));
}

#[test]
fn declarations_are_discovered_in_name_order_and_a_broken_one_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    for id in ["z.z", "a.b"] {
        std::fs::write(
            dir.path().join(format!("{id}.yaml")),
            VALID.replace("a.b", id),
        )
        .unwrap();
    }
    std::fs::write(dir.path().join("broken.yaml"), "id: broken\n").unwrap();
    std::fs::write(dir.path().join("a.b.rhai"), "").unwrap();
    let (found, problems) = declarations(dir.path());
    let ids: Vec<&str> = found.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["a.b", "z.z"]);
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with("widgets/broken.yaml: "),
        "{problems:?}"
    );
    assert!(
        declarations(Path::new("/nowhere")).0.is_empty(),
        "no directory, no widgets"
    );
}

#[test]
fn a_widget_reads_only_what_reads_and_names_only_what_exists() {
    let (_repo, ctx) = context();
    let of = |text: &str| resolve(&ctx, &declaration(text, "a.b.yaml").unwrap());
    assert!(of(VALID).is_ok());
    let absent = of(&VALID.replace("health.status", "no.such")).expect_err("refused");
    assert!(absent.contains("no capability 'no.such'"), "{absent}");
    let writes = of(&VALID.replace("health.status", "mesh.record.write")).expect_err("refused");
    assert!(writes.contains("a widget only reads"), "{writes}");
    let action = format!("{VALID}actions:\n  - id: x\n    title: X\n    capability: no.such\n");
    assert!(of(&action).expect_err("refused").contains("action 'x'"));
    let unreachable = action.replace("no.such", "peers.announce");
    let only_mcp = ctx
        .registry
        .get("peers.announce")
        .unwrap()
        .exposure
        .http
        .is_none();
    assert_eq!(
        of(&unreachable).is_err(),
        only_mcp,
        "an action needs a route and a tool"
    );
}

#[test]
fn a_script_is_a_sandboxed_projection_whose_answer_is_typed() {
    let run = |script: &str| project(script, json!({ "n": 3 }), Some("s"));
    let view =
        run("fn project(data, subject) { #{ headline: `${data.n} ${subject}`, state: \"ok\" } }")
            .expect("a view");
    assert_eq!((view.headline.as_str(), view.state.as_str()), ("3 s", "ok"));
    let typo = run("fn project(d, s) { #{ headline: \"h\", state: \"ok\", fakts: [] } }");
    assert!(typo.expect_err("refused").contains("fakts"));
    assert!(
        run("fn project(d, s) { loop { } }").is_err(),
        "endless work is stopped"
    );
    assert!(
        run("fn project(d, s) { read_file(\"/etc/hosts\") }").is_err(),
        "no file system"
    );
    assert!(
        run("fn other() { 1 }").is_err(),
        "the entry point is required"
    );
    assert!(run("fn project(").is_err(), "a script that does not parse");
}

#[test]
fn every_shipped_widget_answers_in_a_repository_that_has_nothing_to_show() {
    let (_repo, ctx) = context();
    let listed = list(&ctx).expect("a list");
    assert_eq!(listed.problems, Vec::<String>::new());
    let ids: Vec<&str> = listed.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["governance.status", "intent.control", "mesh.status"]);
    for id in ids {
        let first = read(&ctx, id, None, false).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!first.view.headline.is_empty() && first.text.contains(&first.view.headline));
        assert_eq!(
            first.revision,
            read(&ctx, id, None, false).unwrap().revision,
            "{id}: unchanged"
        );
        assert_eq!(first.revision.len(), 16);
    }
    let drawn = read(&ctx, "mesh.status", None, true).unwrap();
    let plain = read(&ctx, "mesh.status", None, false).unwrap();
    assert!(drawn.html.is_some_and(|h| h.contains("data-part=\"view\"")));
    assert_eq!(
        (plain.html, plain.revision),
        (None, drawn.revision),
        "one state, drawn or not"
    );
    assert!(matches!(
        read(&ctx, "../kinds", None, false),
        Err(CapabilityError::NotFound(_))
    ));
}

/// The declaration of the intent widget over answers of the shape the capabilities give.
fn intent(records: Value, subject: Option<&str>) -> Result<Projection, String> {
    let script = std::fs::read_to_string(shipped().join("widgets/intent.control.rhai")).unwrap();
    let one = |id: &str, stage: &str, met: bool| {
        json!({ "id": id, "title": format!("Title {id}"), "stage": stage,
            "verdict": { "state": "unknown" },
            "milestones": [{ "id": "m1", "status": "ACTIVE" }, { "id": "m2" }],
            "satisfaction": [{ "criterion": "c", "evidence": "test", "state": "not_run", "met": met }] })
    };
    let intents =
        json!({ "intents": [one("planned", "planned", false), one("live", "executing", true)] });
    project(
        &script,
        json!({ "repository": { "repository": { "root": "/x/r", "git": { "branch": "main" } } }, "intents": intents, "records": records }),
        subject,
    )
}

#[test]
fn the_intent_widget_shows_the_work_under_way_and_its_observations() {
    let record = |task: &str, kind: &str| json!({ "task": task, "kind": kind, "title": task, "status": "open" });
    let records = json!({ "active": true, "records": [
        record("live", "observation"), record("planned", "observation"), record("live", "decision")] });
    let view = intent(records.clone(), None).expect("a view");
    assert_eq!(
        view.subject.as_deref(),
        Some("live"),
        "what is being worked on comes first"
    );
    assert_eq!(
        view.progress,
        Some(Progress {
            label: "Criteria met".into(),
            done: 1,
            total: 1
        })
    );
    assert_eq!(
        view.sections[0].items.len(),
        1,
        "this intent's observations and no other record"
    );
    let facts: Vec<&str> = view.facts.iter().map(|f| f.value.as_str()).collect();
    assert_eq!(facts[..2], ["r", "main"], "the checkout and its branch");
    assert_eq!(view.sections[1].items[1].state, "missing");
    assert_eq!(
        intent(records, Some("planned")).unwrap().subject.as_deref(),
        Some("planned")
    );
    assert!(intent(Value::Null, Some("absent"))
        .expect_err("refused")
        .contains("absent"));
    let unread = intent(Value::Null, None).unwrap();
    assert!(
        unread.sections[0].empty.contains("could not be read"),
        "never shown as none"
    );
    let none = intent(json!({ "active": false, "records": [] }), None).unwrap();
    assert!(none.sections[0].empty.contains("no mesh"));
}

/// A source that did not answer is said to be unread, by every widget and in every list.
#[test]
fn no_shipped_widget_shows_an_unread_source_as_nothing() {
    let run = |id: &str, data: Value| {
        let script = std::fs::read_to_string(shipped().join(format!("widgets/{id}.rhai"))).unwrap();
        project(&script, data, None).unwrap_or_else(|e| panic!("{id}: {e}"))
    };
    let mesh = run(
        "mesh.status",
        json!({ "mesh": { "active": true }, "peers": null, "board": null }),
    );
    assert!(
        mesh.headline.contains("unread machines"),
        "{}",
        mesh.headline
    );
    assert!(mesh
        .sections
        .iter()
        .all(|s| s.empty.contains("could not be read")));
    let machine = json!({ "name": "m", "local": true, "runtimes": [
        { "liveness": "own" }, { "liveness": "live" }, { "liveness": "expired" }] });
    let here = run(
        "mesh.status",
        json!({ "mesh": { "active": true },
        "peers": { "machines": [machine] }, "board": { "peers": [] } }),
    );
    assert_eq!(
        here.sections[0].items[0].detail, "2 of 3 runtimes live",
        "this process is live too"
    );
    let owed = run(
        "governance.status",
        json!({ "closure": null, "rules": null }),
    );
    assert!(owed.sections[0].empty.contains("could not be read"));
    assert_eq!(run("mesh.status", json!({ "mesh": null })).state, "unknown");
}

#[test]
fn the_text_says_what_the_drawing_shows() {
    let (_repo, ctx) = context();
    let mut widget = list(&ctx).unwrap().widgets.remove(1);
    widget.sources[0].error = Some("down".into());
    let text = plain(
        &widget,
        &intent(json!({ "active": true, "records": [] }), None).unwrap(),
    );
    for said in [
        "Intent control [unknown]",
        "Criteria met: 1 of 1",
        "Checkout: r on main",
        "- m1 [ACTIVE]",
        "Nobody has recorded",
        "Not read: repository.info (down)",
    ] {
        assert!(text.contains(said), "{said} is missing from:\n{text}");
    }
}

#[test]
fn an_mcp_host_finds_the_tool_its_drawing_and_the_same_answer() {
    let (_repo, ctx) = context();
    let expected =
        serde_json::to_value(read(&ctx, "intent.control", None, false).unwrap()).unwrap();
    let surface = Surface::new(ctx);
    let tools = surface.tools_json();
    let drawn: Vec<&Value> = tools
        .iter()
        .filter(|t| t["_meta"].get("ui").is_some())
        .collect();
    assert_eq!(drawn.len(), 1, "one tool is drawn");
    assert_eq!(drawn[0]["name"], "majordomus_widget");
    assert_eq!(drawn[0]["_meta"]["ui"]["resourceUri"], APP_URI);
    let resources = surface.resources_json();
    let listed = resources
        .iter()
        .find(|r| r["uri"] == APP_URI)
        .expect("the resource is listed");
    assert_eq!(listed["mimeType"], APP_MEDIA_TYPE);
    let page = surface.read(APP_URI).expect("the document");
    assert_eq!(page.media_type, APP_MEDIA_TYPE);
    assert!(page.text.contains("<mj-widget data-host=\"mcp\">"));
    assert_eq!(
        page.text.matches("</script").count(),
        1,
        "the inline script closes once"
    );
    assert!(!page.text.contains(" src="), "the frame may load nothing");
    match surface
        .call("majordomus_widget", &json!({}))
        .expect("a call")
    {
        ToolOutcome::Ok(value) => assert_eq!(value, expected, "the same view as every caller's"),
        other => panic!("{other:?}"),
    }
}

/// `mesh.records` answers this machine only. A widget that composes it must not be a way
/// around that for a caller on another one.
#[test]
fn a_remote_caller_reads_no_widget() {
    let (_repo, ctx) = context();
    match Surface::new(ctx)
        .call_from("majordomus_widget", &json!({}), true)
        .unwrap()
    {
        ToolOutcome::Refused { code, .. } => assert_eq!(code, "forbidden"),
        other => panic!("{other:?}"),
    }
    let registry = CapabilityRegistry::builder()
        .with_builtin(builtin::all())
        .build()
        .unwrap();
    assert!(!registry.get(READ).unwrap().execution.admits_remote());
}

#[test]
fn the_subject_stands_wherever_its_placeholder_does() {
    let mut value =
        json!({ "task": "{subject}", "scope": ["a/{subject}.yaml", 1], "n": { "s": "x" } });
    about(&mut value, "i1");
    assert_eq!(
        value,
        json!({ "task": "i1", "scope": ["a/i1.yaml", 1], "n": { "s": "x" } })
    );
}

/// The mesh takes a record only from a session whose live claim holds the record's paths, so a
/// widget that offers the record offers a claim that is wide enough for it.
#[test]
fn the_claim_the_intent_widget_offers_covers_the_record_it_offers() {
    let text = std::fs::read_to_string(shipped().join("widgets/intent.control.yaml")).unwrap();
    let widget = declaration(&text, "intent.control.yaml").unwrap();
    let scope = |capability: &str| {
        let action = widget.actions.iter().find(|a| a.capability == capability);
        action.and_then(|a| a.input.get("scope")).cloned()
    };
    let claimed = scope("mesh.claim").expect("a claim with a scope");
    assert_eq!(Some(&claimed), scope("mesh.record.write").as_ref());
    assert_eq!(claimed, json!([".ai/repo/project/intents/{subject}.yaml"]));
}

#[test]
fn a_widget_has_a_page_whose_address_names_what_it_shows() {
    let (_repo, ctx) = context();
    let page = |query: &[(&str, &str)]| {
        let query: Vec<(String, String)> = query
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let view = crate::ui::widgets::screen(&ctx, &query, "/widget.js");
        (view.status, view.main.render())
    };
    let (status, html) = page(&[("widget", "mesh.status"), ("subject", "a\"b")]);
    assert_eq!(status, 200);
    assert!(html.contains("data-addressed") && html.contains("data-subject=\"a&quot;b\""));
    let (_, plain) = page(&[("widget", "mesh.status")]);
    assert!(plain.contains("data-addressed") && !plain.contains("data-subject=\"a"));
    let (status, gallery) = page(&[]);
    assert_eq!(status, 200);
    assert!(!gallery.contains("data-addressed"));
    for id in ["governance.status", "intent.control", "mesh.status"] {
        assert!(gallery.contains(&format!("data-widget=\"{id}\"")), "{id}");
    }
    // a name the remembered list does not hold is looked up again before it is refused
    assert_eq!(page(&[("widget", "none")]).0, 404);
}
