//! `majordomus generate`: write the committed projections, or with `--check` say whether
//! the committed ones still match the registry. Check mode writes nothing.

use std::io::Write;

use crate::app::App;
use crate::cli::{GenerateArgs, GenerateTarget};
use crate::error::{Error, Result};
use crate::generate::{self, Target};

/// Run `majordomus generate`.
pub fn run(args: GenerateArgs) -> Result<u8> {
    let app = App::load(&args.repo)?;
    // Before anything is planned, and before anything is judged: an executable of another
    // generation rewrites every artifact from a model this tree does not have, and nothing
    // in the bytes says so, so the damage reads as an ordinary regeneration. Where the
    // repository being generated is the one that declares this executable, the two must be
    // the same generation.
    refuse_foreign_generation(&app)?;
    let targets: &[Target] = match args.target {
        GenerateTarget::All => Target::ALL,
        // not a committed projection of this tree: what `update` writes into a layer, keyed
        // by its policy, and so no target of the manifest (I4823)
        GenerateTarget::Skills => return skills(&app, &args),
        GenerateTarget::Openapi => &[Target::OpenApi],
        GenerateTarget::Docs => &[Target::Docs],
        GenerateTarget::Benchmarks => &[Target::Benchmarks],
        GenerateTarget::Registry => &[Target::Registry],
        GenerateTarget::Allow => &[Target::Allow],
        GenerateTarget::Providers => &[Target::Providers],
        GenerateTarget::Editors => &[Target::Editors],
        GenerateTarget::Site => &[Target::Site],
        GenerateTarget::Distribution => &[Target::Distribution],
        GenerateTarget::Manifest => &[Target::Manifest],
        GenerateTarget::Web => &[Target::Web],
        GenerateTarget::Changelog => &[Target::Changelog],
        GenerateTarget::Deployment => &[Target::Deployment],
        GenerateTarget::Graph => &[Target::Graph],
        GenerateTarget::Entities => &[Target::Entities],
        GenerateTarget::Design => &[Target::Design],
        GenerateTarget::Economics => &[Target::Economics],
    };
    let artifacts = generate::plan(&app, targets)?;
    // the contract before the bytes: an artifact that carries no provenance, declares an
    // encoding its suffix contradicts, or breaks the schema it names is never written and
    // never reported in sync
    let schemas = generate::GeneratedSchemas::load(&app.share.generated_schemas_dir())?;
    generate::verify(&artifacts, &schemas)?;
    let root = args
        .out
        .clone()
        .unwrap_or_else(|| app.repository.root().to_path_buf());
    // An editor's project file at a projected path that this generator did not write is the
    // person's, and nothing here overwrites it; a projection the plan no longer contains is
    // ours and stale (ADR 0140). Both only where the editors were planned.
    let editors = targets.contains(&Target::Editors);
    let conflicts = if editors {
        crate::editors::conflicts(&root, &artifacts)
    } else {
        Vec::new()
    };
    if !conflicts.is_empty() {
        return Err(Error::Refused {
            code: REFUSED,
            reason: format!(
                "generate: {} would overwrite a file this generator did not write: {}. Move each \
                 aside or fold it into its canonical source (.ai/repo/skills/, the justfile), \
                 then run `majordomus generate editors` again; `majordomus capabilities call \
                 editors.status` names each file's state",
                conflicts.len(),
                conflicts.join(", ")
            ),
        });
    }
    let orphans = if editors {
        crate::editors::orphans(&root, &artifacts)
    } else {
        Vec::new()
    };
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    if args.check {
        if !orphans.is_empty() {
            return Err(Error::Stale {
                files: orphans.iter().map(|o| format!("{o} (orphaned)")).collect(),
            });
        }
        generate::check(&root, &artifacts)?;
        for a in &artifacts {
            writeln!(
                out,
                "OK   generated   {} — {}, matches the registry",
                a.path,
                a.schema.as_deref().unwrap_or(a.format.suffix())
            )
            .map_err(Error::Transport)?;
        }
        writeln!(out, "generate --check: in sync").map_err(Error::Transport)?;
    } else {
        for removed in crate::editors::remove_orphans(&root, &orphans) {
            tracing::info!(path = %removed, "an orphaned editor projection was removed: its skill is no longer active");
        }
        for path in generate::write(&root, &artifacts)? {
            writeln!(
                out,
                "{}",
                path.strip_prefix(&root).unwrap_or(&path).display()
            )
            .map_err(Error::Transport)?;
        }
    }
    Ok(0)
}

/// `majordomus generate skills`: the pointer of every workflow skill in the directory of each
/// provider the policy's projections name, one line per pointer — `create`, `update`,
/// `unchanged`, or `keep` with the reason. A file this generator did not write is kept and
/// named, never overwritten, and does not fail the run; `--check` exits 10 while anything
/// would be created or updated. Nothing is removed: a pointer the plan no longer holds is
/// `generate editors`' to judge, not `update`'s (I4823).
fn skills(app: &App, args: &GenerateArgs) -> Result<u8> {
    use crate::editors::{plan_for, pointer_acts, PointerAct, Reach};
    let loaded = crate::policy::LoadedPolicy::load(&app.repository)?;
    let root = args
        .out
        .clone()
        .unwrap_or_else(|| app.repository.root().to_path_buf());
    let plan = plan_for(
        &app.context.index,
        &app.context.registry,
        app.repository.root(),
        crate::VERSION,
        Reach::WorkflowSkills(&loaded.policy),
    );
    let schemas = generate::GeneratedSchemas::load(&app.share.generated_schemas_dir())?;
    generate::verify(&plan.artifacts, &schemas)?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut due = Vec::new();
    for (a, act) in plan
        .artifacts
        .iter()
        .zip(pointer_acts(&root, &plan.artifacts))
    {
        let line = match act {
            PointerAct::Create => format!("create {}", a.path),
            PointerAct::Update => format!("update {}", a.path),
            PointerAct::Unchanged => format!("unchanged {}", a.path),
            PointerAct::Keep(why) => {
                let name = std::path::Path::new(&a.path)
                    .parent()
                    .and_then(|d| d.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!(
                    "keep {} — {why}: /{name} reaches it, not {}; fold it into that skill or \
                     move it aside, then run majordomus update",
                    a.path, a.source
                )
            }
        };
        writeln!(out, "{line}").map_err(Error::Transport)?;
        if matches!(act, PointerAct::Create | PointerAct::Update) {
            due.push(a.clone());
        }
    }
    if args.check {
        if due.is_empty() {
            return Ok(0);
        }
        return Err(Error::Stale {
            files: due.iter().map(|a| a.path.clone()).collect(),
        });
    }
    generate::write(&root, &due)?;
    Ok(0)
}

/// Refuse when this executable is not of the generation of the tree it was asked to derive.
///
/// The question is only asked where the repository carries *this* crate's manifest: a
/// foreign repository has no opinion about this executable, and generating there is exactly
/// what a released binary is for. A manifest at the same path that declares some other
/// package — a test fixture's crate, a repository that keeps its own tool at that path — is
/// a foreign repository too, whatever it states.
///
/// Where the repository does declare this crate, three things are asked in turn, and any
/// one of them answered is enough to proceed:
///
/// 1. **The version.** Every artifact carries `majordomus-cli <version>` in its provenance
///    header, so a binary of another version restamps all of them with a version the tree
///    does not have. That is the 0.2.0-into-0.3.1 incident, and the cheapest question.
/// 2. **The generation.** Was this executable built from *these* sources? [`crate::GENERATION`]
///    against the same digest taken over the tree's crate. Equal means it is this tree's
///    executable by construction — which is the ordinary case, because `scripts/derive`
///    builds it from the tree it is about to derive, and it stays true when a session edits
///    a capability and rebuilds.
/// 3. **The model.** When the sources differ, the executable may still be interchangeable:
///    a build from a sibling worktree whose crate differs by a comment produces the same
///    artifacts. So the registry it projects is compared against the registry the tree has
///    committed at `docs/generated/registry.json` — its builtin half, since the declarative
///    kinds in that document are the repository's content and not this executable's model.
///    Equal means the same model, observed rather than assumed, and a correctly-matching
///    prebuilt `MAJORDOMUS_BIN` keeps working without the ten-minute rebuild several
///    sessions set it to avoid.
///
/// None of the three is a verdict about the *tree*. If this executable's model disagrees
/// with a tree it was not built from, the tree is not the thing that is out of date, and
/// saying it was is how this became destructive: the operator's next move is to "fix" the
/// tree by running the command that overwrites it. The refusal names the executable, exits
/// [`REFUSED`](crate::error::Error::Refused) rather than the contract-unmet code a stale
/// artifact uses, and writes nothing.
fn refuse_foreign_generation(app: &App) -> Result<()> {
    let crate_dir = app.repository.root().join(CRATE_DIR);
    let manifest = crate_dir.join("Cargo.toml");
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        return Ok(());
    };
    if package_field(&text, "name").as_deref() != Some(CRATE_NAME) {
        return Ok(());
    }
    // A manifest with no crate root beside it is not a crate this executable could have
    // been built from, and a generation computed over it is a hash of a few files rather
    // than of a model. The tree that does this on purpose is a fixture: a repository
    // written to say "the crate lives here", so that the generator projects the design into
    // it. Reading that as a foreign generation refused three cases for a property their
    // subject does not have — and it was the same refusal that protects a real checkout, so
    // it could not be told apart from the thing it exists to catch.
    //
    // The test is the crate root — `src/lib.rs` or `src/main.rs` — and not the presence of
    // `src/`, because this command writes `src/web/tokens.css` and `src/design/tokens.yaml`
    // into the tree it generates: a directory this executable created a moment ago is not
    // evidence that the tree carries the crate. A real checkout always has the root; a
    // distribution carries no manifest and left above.
    if !crate_dir.join("src/lib.rs").is_file() && !crate_dir.join("src/main.rs").is_file() {
        return Ok(());
    }
    if let Some(declared) = package_version(&text) {
        if declared != crate::VERSION {
            return Err(Error::Refused {
                code: REFUSED,
                reason: format!(
                    "this executable is {running} and {CRATE_DIR}/Cargo.toml declares \
                     {declared}: generating would stamp every artifact with a version this \
                     tree does not have. The tree is not stale; this executable is. \
                     Rebuild it — `cargo build --manifest-path {CRATE_DIR}/Cargo.toml` — or \
                     run `scripts/derive` with MAJORDOMUS_BIN unset, which builds it before \
                     it generates.",
                    running = crate::VERSION,
                ),
            });
        }
    }
    let tree = crate::generation::crate_generation(&crate_dir);
    if tree.as_deref() == Some(crate::GENERATION) {
        return Ok(());
    }
    if projects_the_committed_registry(app) {
        return Ok(());
    }
    Err(Error::Refused {
        code: REFUSED,
        reason: format!(
            "this executable is not of this tree's generation, and deriving with it would \
             rewrite every artifact from a model this tree does not have.\n  \
             executable  {exe}\n              generation {ours}, built from commit {commit}\n  \
             tree        {root}\n              generation {theirs}, over {CRATE_DIR}/{{{inputs}}}\n\
             The tree is not stale; this executable is, so nothing was written and nothing \
             was judged. Rebuild it — `cargo build --manifest-path {CRATE_DIR}/Cargo.toml` \
             — or run `scripts/derive` with MAJORDOMUS_BIN unset, which builds it before it \
             generates. Do not run `majordomus generate` with this executable: that is the \
             move that destroys the artifacts.",
            exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "(unknown path)".into()),
            ours = short(crate::GENERATION),
            commit = short(crate::COMMIT),
            root = app.repository.root().display(),
            theirs = tree.as_deref().map_or("unreadable", short),
            inputs = crate::generation::GENERATION_INPUTS.join(", "),
        ),
    })
}

/// Does this executable project the registry this tree has committed?
///
/// The registry manifest is the model every other artifact is a projection of, and
/// `docs/generated/registry.json` is that model as the tree carries it. Comparing them
/// asks whether this executable and the one that wrote the tree's artifacts agree about
/// what the repository *is* — a property of the model, not of a string.
///
/// Two kinds of member are dropped before comparing, and for the same reason: neither is
/// this executable's model. The provenance members are the wrapper [`generate::Document`]
/// adds — `generator` in particular carries the version, which rule 1 has already decided.
/// The index-derived members are the repository's own content: `declarative_kinds` is
/// whichever kinds the tree has objects of, so a session that adds a document of a new kind
/// makes the committed registry legitimately stale, and comparing that member would report
/// the *executable* as foreign for something the executable had no part in. Any other
/// member is compared, so one added later makes this answer `false` and the derivation
/// refuse — the safe direction.
fn projects_the_committed_registry(app: &App) -> bool {
    let path = app
        .repository
        .root()
        .join(generate::OUT_DIR)
        .join("registry.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(serde_json::Value::Object(committed)) = serde_json::from_str(&text) else {
        return false;
    };
    let serde_json::Value::Object(ours) = generate::registry_manifest(&app.context.registry) else {
        return false;
    };
    match (
        serde_json::to_string(&model_only(committed)),
        serde_json::to_string(&model_only(ours)),
    ) {
        (Ok(theirs), Ok(ours)) => theirs == ours,
        _ => false,
    }
}

/// A registry document with everything that is not this executable's model removed.
fn model_only(members: serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    serde_json::Value::Object(
        members
            .into_iter()
            .filter(|(k, _)| {
                !PROVENANCE_MEMBERS.contains(&k.as_str())
                    && !INDEX_DERIVED_MEMBERS.contains(&k.as_str())
            })
            .collect(),
    )
}

/// The prefix of a digest a diagnostic names — a generation, or the commit a build recorded.
/// The whole value identifies the thing; twelve hex characters distinguish it, which is what
/// a person comparing two lines of a refusal needs.
fn short(digest: &str) -> &str {
    if digest.len() <= SHORT_DIGEST {
        digest
    } else {
        &digest[..SHORT_DIGEST]
    }
}

/// How much of a digest [`short`] keeps.
const SHORT_DIGEST: usize = 12;

/// The members `generate::Document` writes above a document's own: provenance, not model.
const PROVENANCE_MEMBERS: &[&str] = &["schema", "generated", "generator"];

/// The members of the registry document that come from the index rather than from the
/// executable: a property of the repository being derived, and no evidence about which
/// executable is deriving it.
const INDEX_DERIVED_MEMBERS: &[&str] = &["declarative_kinds"];

/// The exit code of a refusal, from the exit-code contract in `docs/CLI.md`: the command
/// declined. Not `CONTRACT_UNMET`, which is what a stale artifact reports — telling them
/// apart is what lets `scripts/derive-check` stop printing "run scripts/derive" at an
/// operator whose executable, not whose tree, is the thing out of date.
const REFUSED: u8 = 15;

/// Where this crate lives in the repository that declares it.
const CRATE_DIR: &str = "apps/majordomus-cli";

/// The name of the crate this executable was built from, as its own manifest declares it.
const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The `version` of the manifest's `[package]` table: the one Rust reader of the authority,
/// [`crate::release::version::declared_in`], and never a second parse of it here.
fn package_version(text: &str) -> Option<String> {
    crate::release::version::declared_in(text)
}

/// One quoted scalar of the manifest's `[package]` table. Read without a TOML parser,
/// because the fields wanted here are quoted scalars in a table whose header is
/// unambiguous, and a dependency to read them would be a dependency this crate argues
/// against carrying.
fn package_field(text: &str, key: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim();
        let value = rest.split('#').next().unwrap_or(rest).trim();
        return Some(value.trim_matches('"').to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        package_field, package_version, short, CRATE_DIR, CRATE_NAME, PROVENANCE_MEMBERS, REFUSED,
    };

    #[test]
    fn a_short_digest_is_short_and_never_panics_on_a_short_input() {
        assert_eq!(short("unknown"), "unknown");
        assert_eq!(short(&"a".repeat(64)).len(), super::SHORT_DIGEST);
    }

    #[test]
    fn the_provenance_members_are_exactly_what_the_document_wrapper_adds() {
        // The model comparison subtracts these from the committed registry document. If the
        // wrapper ever adds a fourth, this fails here rather than by quietly comparing a
        // provenance line as if it were part of the model.
        let document = crate::generate::Document::new(
            "registry",
            crate::generate::REGISTRY_SCHEMA,
            "a source line",
            serde_json::json!({ "modules": [] }),
        );
        let stamped = document.stamped("9.9.9");
        let added: Vec<&str> = stamped
            .as_object()
            .expect("a stamped document is an object")
            .keys()
            .filter(|k| k.as_str() != "modules")
            .map(String::as_str)
            .collect();
        assert_eq!(added, PROVENANCE_MEMBERS);
    }

    #[test]
    fn the_registry_model_carries_no_provenance_member_of_its_own() {
        // otherwise the subtraction would remove part of the model and two generations that
        // differ only there would compare equal
        let registry = crate::capability::registry::CapabilityRegistry::builder()
            .build()
            .expect("an empty registry composes");
        let model = crate::generate::registry_manifest(&registry);
        for member in PROVENANCE_MEMBERS {
            assert!(
                model.get(member).is_none(),
                "the registry model declares {member}, which the comparison drops"
            );
        }
    }

    #[test]
    fn a_refusal_is_not_the_code_a_stale_artifact_reports() {
        // the whole point of the distinction: derive-check must be able to tell "your
        // executable is wrong" from "your tree is stale", and it only has the exit code
        let stale = crate::error::Error::Stale {
            files: vec!["docs/generated/registry.json".into()],
        };
        assert_ne!(REFUSED, stale.exit_code());
    }

    #[test]
    fn a_manifest_declaring_another_crate_is_a_foreign_repository() {
        // A fixture's crate at the path this repository keeps its own tool: the version it
        // states is that crate's, and no opinion about this executable.
        let fixture = "[package]\nname = \"fixture\"\nversion = \"1.0.0\"\n";
        assert_ne!(package_field(fixture, "name").as_deref(), Some(CRATE_NAME));
        let own = format!("[package]\nname = \"{CRATE_NAME}\"\nversion = \"0.3.1\"\n");
        assert_eq!(package_field(&own, "name").as_deref(), Some(CRATE_NAME));
        // `name` is not the prefix of some other key that happens to start with it
        assert_eq!(
            package_field("[package]\nnamespace = \"x\"\n", "name"),
            None
        );
    }

    #[test]
    fn reads_the_package_version_and_not_a_dependency_version() {
        let manifest = "[package]\nname = \"majordomus-cli\"\nversion = \"0.3.1\"\n\n[dependencies]\nclap = { version = \"4.5\" }\n";
        assert_eq!(package_version(manifest).as_deref(), Some("0.3.1"));
    }

    #[test]
    fn a_version_outside_the_package_table_is_not_the_package_version() {
        let manifest = "[dependencies]\nserde = { version = \"1\" }\n";
        assert_eq!(package_version(manifest), None);
    }

    #[test]
    fn a_trailing_comment_is_not_part_of_the_version() {
        let manifest = "[package]\nversion = \"1.2.3\"   # bumped by `release version`\n";
        assert_eq!(package_version(manifest).as_deref(), Some("1.2.3"));
    }

    /// The guard's subject is a crate, and a directory holding only a manifest is not one.
    /// Both directions, because the exemption is only safe while the loaded case still
    /// refuses: a tree that carries source of another generation is what this protects.
    #[test]
    fn a_manifest_with_no_source_beside_it_is_not_a_crate_of_any_generation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let crate_dir = dir.path().join(CRATE_DIR);
        std::fs::create_dir_all(&crate_dir).expect("crate dir");
        std::fs::write(
            crate_dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{CRATE_NAME}\"\nversion = \"{}\"\n",
                crate::VERSION
            ),
        )
        .expect("manifest");

        assert!(
            crate::generation::crate_generation(&crate_dir).is_some(),
            "a manifest alone still hashes to something, which is the trap"
        );
        assert_ne!(
            crate::generation::crate_generation(&crate_dir).as_deref(),
            Some(crate::GENERATION),
            "and that something is not this executable's generation"
        );
        assert!(
            !crate_dir.join("src/lib.rs").is_file() && !crate_dir.join("src/main.rs").is_file(),
            "the fixture under test carries no crate root"
        );

        // and what this command writes into the tree it generates does not make one: a
        // `src/` full of generated stylesheets is still not a crate
        std::fs::create_dir_all(crate_dir.join("src/web")).expect("src/web");
        std::fs::write(crate_dir.join("src/web/tokens.css"), ":root{}\n").expect("token css");
        assert!(
            !crate_dir.join("src/lib.rs").is_file() && !crate_dir.join("src/main.rs").is_file(),
            "a directory the generator created is not evidence of the crate"
        );

        // with a crate root beside it, the generation is the tree's and differs from ours:
        // the case the guard exists for, still a refusal
        std::fs::write(crate_dir.join("src/main.rs"), "fn main() {}\n").expect("source");
        assert!(crate_dir.join("src/main.rs").is_file());
        assert_ne!(
            crate::generation::crate_generation(&crate_dir).as_deref(),
            Some(crate::GENERATION)
        );
    }

    // ---- `generate editors`, in process, over a repository with one skill

    fn skill_repository() -> crate::synthetic::SyntheticRepository {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let root = repo.root().to_path_buf();
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let sources =
            std::fs::read_to_string(root.join(".ai/repo/knowledge/sources.yaml")).unwrap();
        put(
            ".ai/repo/knowledge/sources.yaml",
            &format!("{sources}  - id: skill\n    kind: skill\n    discovery: vcs\n    pathspec: ':(glob).ai/repo/skills/*/SKILL.md'\n    required: false\n"),
        );
        put(
            ".ai/repo/skills/triage/SKILL.md",
            "---\nschema: skill/v1\nid: triage\nversion: 1\ntitle: Triage\ndescription: Sort a report.\nstatus: active\ntags: [t]\n---\n# Purpose\n\nSort.\n\n# Procedure\n\n1. Sort.\n\n# Output\n\nSorted.\n",
        );
        repo
    }

    fn editors(root: &std::path::Path, check: bool) -> crate::error::Result<u8> {
        super::run(crate::cli::GenerateArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(root.to_path_buf()),
                discovery: crate::cli::DiscoveryMode::Filesystem,
                strict: false,
                share: Some(crate::synthetic::crate_share()),
            },
            target: crate::cli::GenerateTarget::Editors,
            check,
            out: None,
        })
    }

    #[test]
    fn generate_editors_writes_checks_refuses_a_stranger_and_removes_an_orphan() {
        let repo = skill_repository();
        let root = repo.root().to_path_buf();
        let projected = root.join(".agents/skills/triage/SKILL.md");

        assert_eq!(editors(&root, false).unwrap(), 0);
        assert!(projected.is_file());
        assert_eq!(
            editors(&root, true).unwrap(),
            0,
            "what was written is in sync"
        );

        // a file somebody wrote at the projected path is refused by name, and kept
        let mine = "---\nname: triage\ndescription: mine\n---\nmine\n";
        std::fs::write(&projected, mine).unwrap();
        let refused = editors(&root, false).unwrap_err();
        assert!(
            matches!(refused, crate::error::Error::Refused { code: REFUSED, .. }),
            "{refused}"
        );
        assert!(
            refused
                .to_string()
                .contains(".agents/skills/triage/SKILL.md"),
            "{refused}"
        );
        assert_eq!(std::fs::read_to_string(&projected).unwrap(), mine);
        std::fs::remove_file(&projected).unwrap();
        assert_eq!(editors(&root, false).unwrap(), 0);

        // the skill is retired: its projection is an orphan the check names and generate removes
        std::fs::remove_dir_all(root.join(".ai/repo/skills/triage")).unwrap();
        let stale = editors(&root, true).unwrap_err().to_string();
        assert!(
            stale.contains(".agents/skills/triage/SKILL.md (orphaned)"),
            "{stale}"
        );
        assert_eq!(editors(&root, false).unwrap(), 0);
        assert!(!projected.exists());
        assert_eq!(editors(&root, true).unwrap(), 0);
    }

    // ---- `generate skills`, what `majordomus update` runs, over the same repository

    fn skills(root: &std::path::Path, check: bool) -> crate::error::Result<u8> {
        super::run(crate::cli::GenerateArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(root.to_path_buf()),
                discovery: crate::cli::DiscoveryMode::Filesystem,
                strict: false,
                share: Some(crate::synthetic::crate_share()),
            },
            target: crate::cli::GenerateTarget::Skills,
            check,
            out: None,
        })
    }

    /// The policy of the repository at `root`, naming these providers' projections.
    fn name_providers(root: &std::path::Path, providers: &[&str]) {
        let mut policy = "version: 1\ncontext:\n  always_loaded_budget_lines: 150\n".to_string();
        if !providers.is_empty() {
            policy.push_str("projections:\n");
            for p in providers {
                policy.push_str(&format!("  - provider: {p}\n    target: {p}.md\n"));
            }
        }
        std::fs::write(root.join(".ai/repo/policy.yaml"), policy).unwrap();
    }

    #[test]
    fn generate_skills_writes_each_pointer_once_and_keeps_a_hand_written_one() {
        let repo = skill_repository();
        let root = repo.root().to_path_buf();
        name_providers(&root, &["agents", "claude-code"]);
        let shared = root.join(".agents/skills/triage/SKILL.md");
        let claude = root.join(".claude/skills/triage/SKILL.md");

        assert_eq!(
            skills(&root, true).unwrap_err().exit_code(),
            10,
            "both are due"
        );
        assert!(!claude.exists(), "a check writes nothing");
        assert_eq!(skills(&root, false).unwrap(), 0);
        let written = std::fs::read_to_string(&claude).unwrap();
        assert!(
            written.contains(".ai/repo/skills/triage/SKILL.md"),
            "{written}"
        );
        assert!(shared.is_file());
        assert!(
            !root.join(".claude/skills/proceed").exists() && !root.join(".zed").exists(),
            "no command's pointer, no task list"
        );
        assert_eq!(skills(&root, true).unwrap(), 0, "in sync");
        assert_eq!(skills(&root, false).unwrap(), 0);
        assert_eq!(
            std::fs::read_to_string(&claude).unwrap(),
            written,
            "the same bytes"
        );

        // a file somebody wrote at the path is kept, and the run still succeeds
        let mine = "---\nname: triage\ndescription: mine\n---\nmine\n";
        std::fs::write(&claude, mine).unwrap();
        assert_eq!(skills(&root, false).unwrap(), 0);
        assert_eq!(skills(&root, true).unwrap(), 0, "a kept file is not due");
        assert_eq!(std::fs::read_to_string(&claude).unwrap(), mine);

        // a pointer that went missing is due again
        std::fs::remove_file(&shared).unwrap();
        let stale = skills(&root, true).unwrap_err();
        assert!(
            matches!(&stale, crate::error::Error::Stale { files } if files == &[".agents/skills/triage/SKILL.md"]),
            "{stale}"
        );
        assert_eq!(skills(&root, false).unwrap(), 0);
        assert!(shared.is_file());
    }

    #[test]
    fn generate_skills_writes_only_for_the_providers_the_policy_names() {
        let repo = skill_repository();
        let root = repo.root().to_path_buf();
        name_providers(&root, &[]);
        assert_eq!(skills(&root, false).unwrap(), 0);
        assert!(!root.join(".agents").exists() && !root.join(".claude").exists());

        name_providers(&root, &["agents"]);
        assert_eq!(skills(&root, false).unwrap(), 0);
        assert!(root.join(".agents/skills/triage/SKILL.md").is_file());
        assert!(!root.join(".claude").exists(), "Claude Code is not named");
    }

    /// A justfile `just` cannot describe refuses the whole target: a task list that exists
    /// only where the runner could be asked is not derived from the tree.
    #[test]
    fn generate_editors_refuses_where_the_justfile_cannot_be_read() {
        let repo = skill_repository();
        let root = repo.root().to_path_buf();
        std::fs::write(root.join("justfile"), "this is { not a justfile\n").unwrap();
        let refused = editors(&root, false).unwrap_err();
        assert!(
            matches!(refused, crate::error::Error::Refused { code: 12, .. }),
            "{refused}"
        );
        assert!(refused.to_string().contains("install `just`"), "{refused}");
        assert!(!root.join(".agents").exists(), "nothing is half-written");
    }

    /// `generate entities` writes the entity projection and not the graph it is read from,
    /// and a check right after it finds the projection in sync.
    #[test]
    fn generate_entities_writes_the_projection_alone() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let declaration = repo.root().join(crate::entity::PUBLICATION);
        std::fs::create_dir_all(declaration.parent().unwrap()).unwrap();
        std::fs::write(
            &declaration,
            "[[kinds]]\nkind = \"rule\"\nprojection = \"entity\"\nroute = \"/rules/\"\n",
        )
        .unwrap();
        let out = tempfile::tempdir().unwrap();
        let entities = |check: bool| {
            super::run(crate::cli::GenerateArgs {
                repo: crate::cli::RepoArgs {
                    repo: Some(repo.root().to_path_buf()),
                    discovery: crate::cli::DiscoveryMode::Filesystem,
                    strict: false,
                    share: Some(crate::synthetic::crate_share()),
                },
                target: crate::cli::GenerateTarget::Entities,
                check,
                out: Some(out.path().to_path_buf()),
            })
        };
        assert_eq!(entities(false).unwrap(), 0);
        let generated = out.path().join("docs/generated");
        let doc: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(generated.join("entities.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(doc["kinds"][0]["kind"], "rule");
        assert!(
            !generated.join("graph.json").exists(),
            "the graph is not a target"
        );
        assert_eq!(entities(true).unwrap(), 0, "what was written is in sync");
    }
}
