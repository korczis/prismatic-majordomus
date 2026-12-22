use super::*;
use crate::capability::builtin;
use std::process::Command;

/// A repository with capability files, as (name, text).
struct Repository(tempfile::TempDir);

impl Repository {
    fn with(files: &[(&str, &str)]) -> Self {
        let repo = Repository(tempfile::tempdir().expect("a directory"));
        repo.git(&["init", "-q"]);
        repo.git(&["config", "user.name", "t"]);
        repo.git(&["config", "user.email", "t@example.invalid"]);
        for (name, text) in files {
            repo.write(name, text);
        }
        repo
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.path().join(REPOSITORY).join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("created");
        std::fs::write(path, text).expect("written");
    }

    fn git(&self, args: &[&str]) {
        let mut git = Command::new("git");
        for (key, _) in std::env::vars().filter(|(k, _)| k.starts_with("GIT_")) {
            git.env_remove(key);
        }
        let out = git.arg("-C").arg(self.0.path()).args(args).output();
        let out = out.expect("git runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--no-verify", "-m", "x"]);
    }

    fn load(&self, uncommitted: bool) -> Loaded {
        let all = builtin::all();
        load(
            None,
            self.0.path(),
            all.iter().map(|e| &e.capability),
            uncommitted,
        )
    }

    /// The one refusal, when nothing else was loaded.
    fn refusal(&self) -> String {
        let loaded = self.load(true);
        assert_eq!(loaded.scripted.len(), 0);
        assert_eq!(loaded.diagnostics.len(), 1, "{:#?}", loaded.diagnostics);
        let d = &loaded.diagnostics[0];
        format!("{}: {}", d.path.as_deref().unwrap_or_default(), d.message)
    }
}

const COUNT: &str = "schema: capability/v1
id: demo.count
title: Count
description: Adds one
input:
  properties:
    n:
      type: integer
output:
  type: integer
cases:
  - name: one
    input:
      n: 1
";

const ADD: &str = "fn run(i) { (if \"n\" in i { i.n } else { 0 }) + 1 }";

fn changed(from: &str, to: &str) -> String {
    assert!(COUNT.contains(from), "{from}");
    let yaml = COUNT.replace(from, to);
    Repository::with(&[("count.yaml", &yaml), ("count.rhai", ADD)]).refusal()
}

#[test]
fn two_files_are_a_capability_of_the_registry_on_every_surface() {
    let repo = Repository::with(&[("count.yaml", COUNT), ("count.rhai", ADD)]);
    repo.commit();
    let loaded = repo.load(false);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let registry = crate::capability::CapabilityRegistry::builder()
        .with_modules(builtin::modules())
        .with_scripted(loaded)
        .build()
        .expect("a registry");
    let c = registry.get("demo.count").expect("registered");
    assert_eq!(
        registry.by_mcp_tool("majordomus_demo_count").map(|c| &c.id),
        Some(&c.id)
    );
    let route = registry.by_http(HttpMethod::Get, "/api/v1/demo/count");
    assert_eq!(route.map(|c| &c.id), Some(&c.id));
    assert_eq!(
        (c.execution.effect, c.execution.local_only),
        (Effect::Read, false)
    );
    assert!(c.provenance.callable());
    assert_eq!(c.output.name.as_deref(), Some("demo.count.output"));
}

#[test]
fn it_runs_and_its_input_and_its_answer_are_held_to_their_schemas() {
    let synthetic = crate::synthetic::SyntheticRepository::small().expect("a repository");
    let ctx = synthetic.context().expect("a context");
    let files = [("count.yaml", COUNT), ("count.rhai", ADD)];
    let call = |files: &[(&str, &str)], input: Value| {
        let loaded = Repository::with(files).load(true);
        assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
        loaded.scripted[0].executable().handler.call(&ctx, input)
    };
    assert_eq!(call(&files, json!({ "n": 4 })), Ok(json!(5)));
    let wrong = call(&files, json!({ "m": 4 }));
    assert!(
        matches!(wrong, Err(CapabilityError::InvalidInput(_))),
        "{wrong:?}"
    );
    let lies = [
        ("count.yaml", COUNT),
        ("count.rhai", "fn run(i) { \"four\" }"),
    ];
    let e = call(&lies, json!({}))
        .expect_err("not an integer")
        .to_string();
    assert!(
        e.contains("count.rhai") && e.contains("declared output"),
        "{e}"
    );
}

#[test]
fn a_definition_that_does_not_hold_names_its_file_and_its_field() {
    for (from, to, says) in [
        ("title: Count", "titel: Count", "titel"),
        ("capability/v1", "capability/v9", "schema"),
        ("demo.count", "demo", "id"),
        ("demo.count", "objects.count", "builtin module"),
        ("demo.count", "demo.Count", "id"),
        ("title: Count", "title: \"\"", "title"),
        ("output:\n  type: integer\n", "", "output"),
        ("output:\n  type: integer", "output:\n  type: 7", "output"),
        ("n: 1", "n: x", "cases"),
        ("type: integer\ncases", "$ref: '#/x'\ncases", "$ref"),
        (
            "title: Count",
            "title: Count\nscript: ../count.rhai",
            "script",
        ),
        ("title: Count", "title: Count\nscript: other.rhai", "script"),
        (
            "title: Count",
            "title: Count\ncalls: [demo.none]",
            "no capability demo.none",
        ),
        (
            "title: Count",
            "title: Count\ncalls: [demo.count]",
            "reaches itself",
        ),
        (
            "title: Count",
            "title: Count\nimplements: saver.scene/v0",
            "saver.scene/v1",
        ),
        (
            "title: Count",
            "title: Count\nconfig:\n  a:\n    default: 1",
            "config",
        ),
        (
            "title: Count",
            "title: Count\norigin:\n  url: u\n  commit: c\n  sha256: beef",
            "origin",
        ),
    ] {
        let e = changed(from, to);
        assert!(e.starts_with(".ai/repo/capabilities/count.yaml: "), "{e}");
        assert!(e.contains(says), "{to}: {e}");
    }
}

#[test]
fn what_the_loader_refused_is_handed_on_once_and_not_kept() {
    let body = "fn run(i) {\n    let = 3;\n}";
    let mut loaded = Repository::with(&[("count.yaml", COUNT), ("count.rhai", body)]).load(true);
    let mut sink = Vec::new();
    loaded.report_into(&mut sink);
    assert_eq!(sink.len(), 1, "{sink:#?}");
    assert!(
        sink[0].path.is_some(),
        "a refusal names its file: {sink:#?}"
    );
    assert!(loaded.diagnostics.is_empty(), "handed on, not kept");
    loaded.report_into(&mut sink);
    assert_eq!(sink.len(), 1, "a second hand-over adds nothing");
}

#[test]
fn a_script_that_does_not_compile_names_its_line_and_column() {
    let body = "fn run(i) {\n    let = 3;\n}";
    let e = Repository::with(&[("count.yaml", COUNT), ("count.rhai", body)]).refusal();
    assert!(e.contains(".ai/repo/capabilities/count.rhai:2:"), "{e}");
}

#[test]
fn one_broken_definition_leaves_the_others_standing() {
    let repo = Repository::with(&[
        ("count.yaml", COUNT),
        ("count.rhai", ADD),
        ("broken.yaml", "schema: ["),
    ]);
    let loaded = repo.load(true);
    assert_eq!((loaded.scripted.len(), loaded.diagnostics.len()), (1, 1));
}

#[test]
fn what_differs_from_the_commit_is_not_run_until_its_author_asks() {
    let repo = Repository::with(&[("count.yaml", COUNT), ("count.rhai", ADD)]);
    let loaded = |uncommitted| repo.load(uncommitted).scripted.len();
    assert_eq!((loaded(false), loaded(true)), (0, 1), "never added");
    repo.git(&["add", "-A"]);
    assert_eq!(loaded(false), 0, "added, not committed");
    repo.commit();
    assert_eq!(loaded(false), 1);
    repo.write("count.rhai", "fn run(i) { 7 }");
    assert_eq!(
        (loaded(false), loaded(true)),
        (0, 1),
        "the script was changed"
    );
    repo.git(&["checkout", "-q", "."]);
    std::fs::write(repo.0.path().join(".gitignore"), "*.rhai\n").expect("written");
    assert_eq!(
        loaded(false),
        1,
        "a rule that ignores a committed file changes nothing"
    );
    repo.write("other.yaml", &COUNT.replace("demo.count", "demo.other"));
    repo.write("other.rhai", ADD);
    repo.git(&["add", "-A"]);
    repo.commit();
    let d = repo.load(false).diagnostics;
    assert!(
        d.iter().any(|d| d.message.contains("other.rhai")),
        "an ignored script: {d:#?}"
    );
}

#[test]
fn two_ids_that_would_be_one_tool_are_one_refusal_and_not_a_registry_that_does_not_build() {
    let named = |id: &str| COUNT.replace("demo.count", id);
    let repo = Repository::with(&[
        ("a.yaml", &named("demo.a-b")),
        ("a.rhai", ADD),
        ("b.yaml", &named("demo.a.b")),
        ("b.rhai", ADD),
    ]);
    let loaded = repo.load(true);
    assert_eq!((loaded.scripted.len(), loaded.diagnostics.len()), (1, 1));
    let message = &loaded.diagnostics[0].message;
    assert!(
        message.contains("majordomus_demo_a_b") && message.contains("demo.a-b"),
        "{message}"
    );
    let modules = builtin::modules();
    let registry = crate::capability::CapabilityRegistry::builder().with_modules(modules);
    assert!(registry.with_scripted(loaded).build().is_ok());
}

/// A name defined twice ends the whole document, for every client.
#[test]
fn the_openapi_document_holds_with_what_is_shipped_and_what_a_repository_adds() {
    let files = [("count.yaml", COUNT), ("count.rhai", ADD)];
    let added = Repository::with(&files).load(true);
    let all = builtin::all();
    let own = load(
        Some(&crate::synthetic::crate_share()),
        Path::new("/nonexistent"),
        all.iter().map(|e| &e.capability),
        false,
    );
    assert!(own.diagnostics.is_empty(), "{:#?}", own.diagnostics);
    let registry = crate::capability::CapabilityRegistry::builder()
        .with_modules(builtin::modules())
        .with_scripted(own)
        .with_scripted(added)
        .build()
        .expect("a registry");
    let document = crate::http::openapi::document(&registry, "test", None).expect("a document");
    for route in ["/api/v1/demo/count", "/api/v1/attention/list"] {
        assert!(!document["paths"][route]["get"].is_null(), "{route}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_directory_is_not_followed() {
    let repo = Repository::with(&[("count.yaml", COUNT)]);
    std::fs::write(repo.0.path().join("outside.rhai"), ADD).expect("written");
    let link = repo.0.path().join(REPOSITORY).join("count.rhai");
    std::os::unix::fs::symlink("../../../outside.rhai", link).expect("linked");
    assert!(repo.refusal().contains("not a regular file"));
}

#[test]
fn what_a_definition_calls_decides_who_may_ask_it_and_a_writer_is_refused() {
    let all = builtin::all();
    let find = |want: &dyn Fn(&Capability) -> bool| {
        let mut capabilities = all.iter().map(|e| &e.capability);
        capabilities
            .find(|c| want(c))
            .expect("such a capability")
            .id
            .to_string()
    };
    let calls = |id: &str, name: &str| {
        COUNT
            .replace("title: Count", &format!("title: Count\ncalls: [{id}]"))
            .replace("demo.count", &format!("demo.{name}"))
    };
    let local = find(&|c| c.execution.local_only && c.execution.effect == Effect::Read);
    let repo = Repository::with(&[
        // the caller sorts before what it calls: the order of files decides nothing
        ("a.yaml", &calls("demo.b", "a")),
        ("a.rhai", ADD),
        ("b.yaml", &calls(&local, "b")),
        ("b.rhai", ADD),
    ]);
    let loaded = repo.load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    for s in &loaded.scripted {
        assert!(
            s.executable().capability.execution.local_only,
            "{}",
            s.definition.id
        );
    }
    let writer = find(&|c| c.execution.effect > Effect::Read);
    let e = Repository::with(&[("a.yaml", &calls(&writer, "a")), ("a.rhai", ADD)]).refusal();
    assert!(e.contains(&writer) && e.contains("only reads"), "{e}");
}

#[test]
fn loading_runs_no_capability() {
    let synthetic = crate::synthetic::SyntheticRepository::small().expect("a repository");
    let ctx = synthetic.context().expect("a context");
    assert!(
        ctx.registry.get("attention.list").is_some(),
        "the shipped ones are loaded"
    );
    assert_eq!(ctx.executor.handler_invocations(), 0);
}

/// The order a ceiling is compared in is the one `proofs/Admission.lean` proves about.
#[test]
fn a_ceiling_admits_as_the_model_that_is_proved() {
    let effects = [
        Effect::Read,
        Effect::ProcessState,
        Effect::RepositoryMutation,
    ];
    let table = crate::synthetic::crate_share().join("../proofs/tables/admission.txt");
    let table = std::fs::read_to_string(table).expect("the model's table");
    let mut asked = 0;
    for line in table.lines().filter(|l| !l.starts_with('#')) {
        let words: Vec<&str> = line.split(' ').collect();
        let effect = |i: usize| effects[words[i].parse::<usize>().expect("a rank")];
        assert_eq!((effect(1) <= effect(0)).to_string(), words[2], "{line}");
        asked += 1;
    }
    assert_eq!(asked, effects.len() * effects.len());
}

/// Every shipped definition holds, and every one of its cases is answered as declared: what a
/// new file under `share/capabilities/` is tested by, with nothing written here.
#[test]
fn every_shipped_definition_answers_every_case() {
    let synthetic = crate::synthetic::SyntheticRepository::small().expect("a repository");
    let ctx = synthetic.context().expect("a context");
    let mut ran = 0;
    for c in ctx.registry.iter() {
        if !matches!(c.provenance, Provenance::Scripted { .. }) {
            continue;
        }
        let provider = ctx.registry.cases(c.id.as_str()).expect("cases");
        for case in provider(&CaseContext { index: &ctx.index }) {
            if let Err(e) = ctx.execute(c.id.as_str(), case.input) {
                panic!("{} {}: {e}", c.id, case.name);
            }
            ran += 1;
        }
    }
    assert!(ran >= 18, "{ran} cases ran");
}

const MEMBER: &str = "schema: capability/v1
id: saver-scene.demo
title: Demo
description: Marks of {strands}
implements: saver.scene/v1
config:
  a:
    type: integer
    default: 2
";

const DRAW: &str = "fn draw(model, config, frame) { [] }";

/// The refusal of a member, as `MEMBER` with `from` changed to `to`.
fn member(from: &str, to: &str) -> String {
    assert!(MEMBER.contains(from), "{from}");
    let yaml = MEMBER.replace(from, to);
    Repository::with(&[("demo.yaml", &yaml), ("demo.rhai", DRAW)]).refusal()
}

/// The kind's document schema is the type the files are read into, under its own id.
#[test]
fn the_document_schema_is_the_definition_under_its_own_id() {
    let schema = document_schema();
    assert_eq!(
        schema["$id"],
        json!(format!("https://majordomus.dev/schemas/{SCHEMA_FILE}"))
    );
    assert_eq!(
        schema["x-majordomus-schema"],
        json!("majordomus.capability/v1")
    );
}

/// Two files that define one id: the first stands, and the second is refused naming it.
#[test]
fn an_id_defined_twice_is_refused_naming_where_it_is_defined() {
    let repo = Repository::with(&[
        ("a.yaml", COUNT),
        ("a.rhai", ADD),
        ("b.yaml", COUNT),
        ("b.rhai", ADD),
    ]);
    let loaded = repo.load(true);
    assert_eq!((loaded.scripted.len(), loaded.diagnostics.len()), (1, 1));
    let d = &loaded.diagnostics[0];
    assert_eq!(d.path.as_deref(), Some(".ai/repo/capabilities/b.yaml"));
    assert!(
        d.message
            .contains("demo.count is defined by .ai/repo/capabilities/a.yaml"),
        "{}",
        d.message
    );
}

/// Where git cannot say what the commit holds, nothing is taken as committed.
#[test]
fn a_directory_git_cannot_ask_is_a_refusal_and_not_a_clean_tree() {
    let e = differing(Path::new("/nonexistent/majordomus")).expect_err("no repository");
    assert!(
        e.starts_with("whether it is committed could not be asked: "),
        "{e}"
    );
}

/// A file inside a directory nobody committed differs from the commit as the directory does.
#[test]
fn a_file_in_an_uncommitted_directory_differs_from_the_commit() {
    let dir = tempfile::tempdir().expect("a directory");
    std::fs::write(dir.path().join("a.yaml"), COUNT).expect("written");
    let moved: BTreeSet<String> = ["other".to_string(), "x/".to_string()].into();
    let e = text(dir.path(), "a.yaml", "x", &moved).expect_err("uncommitted");
    assert!(e.contains("x/a.yaml differs from the commit"), "{e}");
    let elsewhere: BTreeSet<String> = ["y/".to_string()].into();
    assert_eq!(
        text(dir.path(), "a.yaml", "x", &elsewhere),
        Ok(COUNT.to_string())
    );
}

/// A file that is not UTF-8 is refused naming it, and not read as something else.
#[test]
fn a_file_that_is_not_text_is_refused_naming_it() {
    let dir = tempfile::tempdir().expect("a directory");
    std::fs::write(dir.path().join("a.yaml"), [0xffu8, 0xfe, 0xfd]).expect("written");
    let e = text(dir.path(), "a.yaml", "x", &BTreeSet::new()).expect_err("not text");
    assert!(e.starts_with("x/a.yaml: "), "{e}");
}

/// What a contract fixes, a member cannot say otherwise: its namespace, its shapes, what it calls
/// and the words its description asks for.
#[test]
fn a_member_that_says_what_its_contract_fixes_is_refused() {
    for (from, to, says) in [
        (
            "saver-scene.demo",
            "demo.scene",
            "is named saver-scene.<name>",
        ),
        (
            "implements: saver.scene/v1",
            "implements: saver.scene/v1\noutput:\n  type: integer",
            "input, output and cases are saver.scene/v1's to say",
        ),
        (
            "implements: saver.scene/v1",
            "implements: saver.scene/v1\ncalls: [repository.info]",
            "calls: saver.scene/v1 gives a member all it may read",
        ),
        (
            "{strands}",
            "{nothing}",
            "description: {nothing} is not one of",
        ),
        ("    default: 2\n", "", "config.a: it has no default"),
        (
            "    type: integer\n",
            "    type: string\n    pattern: \"(\"\n",
            "config.a: ",
        ),
        ("    default: 2", "    default: \"two\"", "config.a: "),
    ] {
        let e = member(from, to);
        assert!(e.starts_with(".ai/repo/capabilities/demo.yaml: "), "{e}");
        assert!(e.contains(says), "{to}: {e}");
    }
}

/// The schemas of a definition are refused when they name shared parts, are not an object, do
/// not compile, or require an input no case shows.
#[test]
fn a_schema_that_does_not_hold_is_refused_naming_its_field() {
    let input = "input:\n  properties:\n    n:\n      type: integer\n";
    for (from, to, says) in [
        (
            "output:\n  type: integer",
            "output:\n  type: object\n  definitions:\n    a:\n      type: integer",
            "output: definitions is not taken",
        ),
        (
            input,
            "input:\n  properties:\n    n:\n      type: integer\n  definitions:\n    a:\n      type: integer\n",
            "input: definitions is not taken",
        ),
        (input, "input:\n  type: object\n", "input: it is not an object schema"),
        (
            input,
            "input:\n  properties:\n    n:\n      type: string\n      pattern: \"(\"\n",
            "input: ",
        ),
        (
            "output:\n  type: integer",
            "output:\n  type: string\n  pattern: \"(\"",
            "output: ",
        ),
    ] {
        let e = changed(from, to);
        assert!(e.starts_with(".ai/repo/capabilities/count.yaml: "), "{e}");
        assert!(e.contains(says), "{to}: {e}");
    }
    let required = COUNT
        .replace(
            "      type: integer\noutput",
            "      type: integer\n  required: [n]\noutput",
        )
        .replace("cases:\n  - name: one\n    input:\n      n: 1\n", "");
    let e = Repository::with(&[("count.yaml", &required), ("count.rhai", ADD)]).refusal();
    assert!(e.contains("cases: the input is not optional"), "{e}");
}

/// A vendored script whose bytes are the ones it was taken as loads.
#[test]
fn a_vendored_script_with_its_own_digest_loads() {
    use sha2::Digest;
    let digest = format!("{:x}", sha2::Sha256::digest(ADD.as_bytes()));
    let yaml = COUNT.replace(
        "title: Count",
        &format!("title: Count\norigin:\n  url: u\n  commit: c\n  sha256: {digest}"),
    );
    let loaded = Repository::with(&[("count.yaml", &yaml), ("count.rhai", ADD)]).load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    assert_eq!(loaded.scripted.len(), 1);
}

/// A definition prints as its definition and the digest of its script, and not its validators.
#[test]
fn a_definition_prints_as_itself_and_its_digest() {
    let loaded = Repository::with(&[("count.yaml", COUNT), ("count.rhai", ADD)]).load(true);
    let s = &loaded.scripted[0];
    let printed = format!("{s:?}");
    assert!(
        printed.starts_with("Scripted") && printed.contains(&s.program.digest),
        "{printed}"
    );
}

/// An input a query string cannot carry, a list, is taken as a body.
#[test]
fn an_input_deeper_than_words_and_numbers_is_posted() {
    let yaml = COUNT
        .replace("      type: integer\noutput", "      type: array\noutput")
        .replace("cases:\n  - name: one\n    input:\n      n: 1\n", "");
    let loaded = Repository::with(&[("count.yaml", &yaml), ("count.rhai", ADD)]).load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let http = loaded.scripted[0].exposure().http.expect("a route");
    assert_eq!(http.method, HttpMethod::Post);
}

/// A definition without cases is tested with one empty input; a member with every fixture of its
/// contract, its own settings in place of the fixture's.
#[test]
fn the_cases_are_one_empty_input_or_the_contracts_fixtures_with_the_members_settings() {
    let yaml = COUNT.replace("cases:\n  - name: one\n    input:\n      n: 1\n", "");
    let loaded = Repository::with(&[("count.yaml", &yaml), ("count.rhai", ADD)]).load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let cases = loaded.scripted[0].cases();
    let cases: Vec<_> = cases
        .into_iter()
        .map(|c| (c.name.to_string(), c.input))
        .collect();
    assert_eq!(cases, [("default".to_string(), json!({}))]);
    let loaded = Repository::with(&[("demo.yaml", MEMBER), ("demo.rhai", DRAW)]).load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let cases = loaded.scripted[0].cases();
    assert!(!cases.is_empty());
    for c in cases {
        assert_eq!(c.input[CONFIG], json!({ "a": 2 }), "{}", c.name);
    }
}

/// A script that throws is the handler's own failure, naming the script.
#[test]
fn a_script_that_throws_fails_its_call() {
    let synthetic = crate::synthetic::SyntheticRepository::small().expect("a repository");
    let ctx = synthetic.context().expect("a context");
    let throws = [
        ("count.yaml", COUNT),
        ("count.rhai", "fn run(i) { throw \"no\" }"),
    ];
    let loaded = Repository::with(&throws).load(true);
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let e = loaded.scripted[0]
        .executable()
        .handler
        .call(&ctx, json!({}));
    assert!(
        matches!(&e, Err(CapabilityError::Internal(m)) if m.contains("count.rhai")),
        "{e:?}"
    );
}
