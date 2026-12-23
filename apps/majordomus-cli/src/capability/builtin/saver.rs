//! The `saver` module: the saver's model and its frames, as capabilities (docs/SAVER.md).
//!
//! The saver draws only what other capabilities answered. These two operations let every
//! surface ask for what it draws — the HTTP routes, an MCP client, the `/ui/saver` screen —
//! through the same library the terminal adapter uses: `saver.model` is what the Rhai
//! derivation inferred from the sources, and `saver.frame` is one still of a scene over it,
//! as text and as coloured runs.
//!
//! Neither stores anything. The frames of a screen share one reading of the model for a few
//! seconds, because reading the overview takes seconds and a screen asks for a frame every few;
//! a frame is drawn anew each time, and `saver.model` itself is always a new reading. Both read the bus, which is the mesh's working state, and so answer a
//! loopback caller only, as `monitor.stream` does (ADR 0220).

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CachePolicy, Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::saver::derive::{Derivation, SCRIPT};
use crate::saver::frame::{self, Still};
use crate::saver::model::Model;
use crate::saver::scene;
use crate::saver::sources::{self, Reader, OVERVIEW};
use crate::{capability, module};

use super::{get, mcp};

/// What the saver reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaverModelInput {
    /// Further capabilities to read besides `dashboard.overview`, comma-separated, each asked
    /// with an empty input. A `saver.` capability is refused: the saver does not draw itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<String>,
    /// Whether the bus (`monitor.stream`, the last hour) is read; default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<bool>,
}

/// One frame of one scene.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaverFrameInput {
    /// The scene, by its name without `saver-scene.` (default the first). An unknown one is
    /// refused, naming the ones there are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// Columns (default 120, kept within 40..320).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    /// Rows (default 36, kept within 12..120).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    /// Settings of the scenes, comma-separated: `rain.density=1.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    /// Where marks are placed: the same seed and seconds over the same model are the same scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Seconds of the scene's own time run before the still is taken (default 5, at most 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// As `saver.model`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<String>,
    /// As `saver.model`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<bool>,
}

impl BenchmarkCases for SaverModelInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new(
            "overview-without-bus",
            SaverModelInput {
                sources: None,
                bus: Some(false),
            },
        )]
    }
}

impl BenchmarkCases for SaverFrameInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // the scenes are timed one by one, as the capabilities they are
        vec![NamedCase::new(
            "first-scene",
            SaverFrameInput {
                width: Some(100),
                height: Some(30),
                seed: Some(7),
                seconds: Some(3.0),
                bus: Some(false),
                ..SaverFrameInput::default()
            },
        )]
    }
}

/// The capabilities named, the overview first, each once; a `saver.` one is refused.
fn capabilities(sources: Option<&str>) -> Result<Vec<String>, CapabilityError> {
    let mut ids = vec![OVERVIEW.to_string()];
    for id in sources.unwrap_or_default().split(',').map(str::trim) {
        if id.is_empty() || ids.iter().any(|i| i == id) {
            continue;
        }
        if id.starts_with("saver.") {
            return Err(CapabilityError::InvalidInput(format!(
                "{id}: the saver draws other capabilities, not itself"
            )));
        }
        ids.push(id.to_string());
    }
    Ok(ids)
}

/// The derivation the distribution ships.
fn derivation(ctx: &Context) -> Result<Derivation, CapabilityError> {
    let root = PathBuf::from(&ctx.index.repository.root);
    let share = crate::share::Share::locate(ctx.index.share.as_deref(), &root).map_err(|e| {
        CapabilityError::Internal(format!("no distribution to read {SCRIPT} from: {e}"))
    })?;
    Derivation::load(&share.dir().join(SCRIPT)).map_err(CapabilityError::Internal)
}

fn model(ctx: &Context, input: SaverModelInput) -> Result<Model, CapabilityError> {
    let ids = capabilities(input.sources.as_deref())?;
    let bus = input.bus.unwrap_or(true);
    let read = sources::read_all(ctx, &ids, Reader::Here, bus);
    derivation(ctx)?
        .run(&Value::Object(read), sources::now())
        .map_err(CapabilityError::Internal)
}

/// How long one reading serves the frames of a screen.
const KEPT: Duration = Duration::from_secs(20);

/// The most readings kept at once.
const READINGS: usize = 16;

/// What a reading is of: the context's reading of the repository, the sources and the bus.
type Asked = (u64, Option<String>, Option<bool>);

static RECENT: Mutex<Vec<(Asked, Instant, Model)>> = Mutex::new(Vec::new());

/// The model, read again when the last reading of the same sources is older than [`KEPT`].
///
/// Kept here and not by the registry's cache: that one promises an answer equal to a new one,
/// and a model states when it was read. The lock is not held while reading, because a source
/// may itself be a capability that draws a frame.
fn recent(
    ctx: &Context,
    sources: Option<String>,
    bus: Option<bool>,
) -> Result<Model, CapabilityError> {
    let asked: Asked = (ctx.reading, sources.clone(), bus);
    let held = || RECENT.lock().unwrap_or_else(PoisonError::into_inner);
    let found = held()
        .iter()
        .find(|(of, at, _)| *of == asked && at.elapsed() < KEPT)
        .map(|(_, _, model)| model.clone());
    if let Some(model) = found {
        return Ok(model);
    }
    let read: Model = ctx
        .execute("saver.model", json!(SaverModelInput { sources, bus }))
        .and_then(typed)?;
    let mut kept = held();
    kept.retain(|(of, at, _)| *of != asked && at.elapsed() < KEPT);
    if kept.len() >= READINGS {
        kept.remove(0);
    }
    kept.push((asked, Instant::now(), read.clone()));
    Ok(read)
}

/// An answer read back as the type its capability declares.
fn typed<T: serde::de::DeserializeOwned>(answer: Value) -> Result<T, CapabilityError> {
    serde_json::from_value(answer).map_err(|e| CapabilityError::Internal(e.to_string()))
}

fn still(ctx: &Context, input: SaverFrameInput) -> Result<Still, CapabilityError> {
    let model = recent(ctx, input.sources.clone(), input.bus)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let members = ctx.registry.members(scene::CONTRACT);
    let changes = input.set.as_deref().unwrap_or_default().split(',');
    let changes: Vec<String> = changes
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    let scenes = scene::configured(&members, &changes).map_err(CapabilityError::InvalidInput)?;
    frame::still(
        &scenes,
        &model,
        input.scene.as_deref(),
        input.width.unwrap_or(120) as usize,
        input.height.unwrap_or(36) as usize,
        input.seed.unwrap_or(1),
        input.seconds.unwrap_or(5.0) as f32,
        now,
    )
    .map_err(CapabilityError::InvalidInput)
}

/// The `saver` module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "saver",
        title: "The saver",
        description: "Generated ASCII art that draws only what the capabilities answered (docs/SAVER.md): a Rhai derivation (share/saver/derive.rhai) infers strands, bands, a wave, a mood and a tempo from dashboard.overview, any named capability and the bus, and the scenes — scripted capabilities that implement `saver.scene/v1`, shipped under share/capabilities or added by a repository under .ai/repo/capabilities — draw them, every colour the source's verdict and unknown never green. It stores nothing; `majordomus saver` animates it in a terminal and `/ui/saver` in a browser.",
        stability: Stability::Experimental,
        capabilities: [
            capability! {
                id: "saver.model",
                title: "What the saver draws",
                description: "The model the saver's Rhai derivation inferred from dashboard.overview, the capabilities named in `sources` and the bus (monitor.stream, the last hour): strands of text with their source's verdict and JSON pointer, bands of numbers, a wave, the bus's newest signals, a mood (the worst verdict word), a tempo, and one provenance line per source saying when it was read or why it could not be. Read anew for every call. Reads only.",
                input: SaverModelInput,
                output: Model,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: mcp("majordomus_saver_model"), http: get("/api/v1/saver/model"), cli: None },
                tags: ["saver", "art", "dashboard", "observability"],
                // the answer says when each source was read, so a kept one is not a new one
                cache: CachePolicy::Disabled,
                handler: model,
            }
            .reads_only_locally(),
            capability! {
                id: "saver.frame",
                title: "One frame of the saver",
                description: "One still of a saver scene (a capability that implements `saver.scene/v1`) over `saver.model`, framed with the scene's caption, the mood, the bus's ticker and every source's provenance: as plain text and as rows of coloured runs (`#rrggbb`). The same seed and seconds over the same model are the same scene. The model is read at most every 20 seconds, and the provenance says when. Reads only.",
                input: SaverFrameInput,
                output: Still,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: mcp("majordomus_saver_frame"), http: get("/api/v1/saver/frame"), cli: None },
                tags: ["saver", "art", "dashboard", "observability"],
                cache: CachePolicy::Disabled,
                handler: still,
            }
            .reads_only_locally(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that read through [`RECENT`] share it: each holds this, and starts with nothing
    /// kept, so that one test's reading is never another's.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn alone() -> std::sync::MutexGuard<'static, ()> {
        let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        RECENT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        guard
    }

    /// A repository and the application over it, with the scenes the crate ships.
    fn loaded() -> (crate::synthetic::SyntheticRepository, crate::app::App) {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let args = crate::cli::RepoArgs {
            discovery: crate::cli::DiscoveryMode::Filesystem,
            share: Some(crate::synthetic::crate_share()),
            ..Default::default()
        };
        let found = crate::repository::Repository::discover(repo.root()).expect("found");
        let app = crate::app::App::load_from(&args, found).expect("loaded");
        (repo, app)
    }

    #[test]
    fn the_sources_are_the_overview_then_each_named_once_and_never_the_saver() {
        assert_eq!(capabilities(None).unwrap(), [OVERVIEW]);
        assert_eq!(
            capabilities(Some("rules.report, dashboard.overview,rules.report,,")).unwrap(),
            [OVERVIEW, "rules.report"]
        );
        assert!(capabilities(Some("saver.frame")).is_err());
    }

    /// The frames of one screen share a reading, other sources have their own, and asking for
    /// the model itself always reads.
    #[test]
    fn the_frames_of_a_screen_share_one_reading() {
        let _alone = alone();
        let (_repo, app) = loaded();
        let ctx = &app.context;
        let ran = |id: &str, input: Value| {
            let before = ctx.executor.handler_invocations();
            ctx.execute(id, input).expect(id);
            ctx.executor.handler_invocations() - before
        };
        let frame = || json!({ "bus": false, "width": 40, "height": 12 });
        let first = ran("saver.frame", frame());
        assert!(first > 2, "the frame, the model and its source: {first}");
        let second = ran("saver.frame", frame());
        assert!(
            second < first,
            "{second} of {first}: the model was read again"
        );
        let other = json!({ "bus": false, "width": 40, "height": 12, "sources": "rules.report" });
        assert!(ran("saver.frame", other) > second, "another source is read");
        assert!(
            ran("saver.model", json!({ "bus": false })) > 1,
            "it is a new reading"
        );
    }

    /// A model of the saver itself is refused before anything is read, whether it is asked for
    /// directly or by a frame.
    #[test]
    fn a_model_of_the_saver_itself_is_refused_before_anything_is_read() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let asked = SaverModelInput {
            sources: Some("saver.frame".into()),
            bus: Some(false),
        };
        let e = model(&ctx, asked);
        assert!(matches!(e, Err(CapabilityError::InvalidInput(_))), "{e:?}");
        let frame = json!({ "bus": false, "sources": "saver.frame" });
        let e = ctx.execute("saver.frame", frame).expect_err("refused");
        assert!(e.to_string().contains("not itself"), "{e}");
    }

    /// An answer that is not the type its capability declares is the handler's own failure.
    #[test]
    fn an_answer_that_is_not_a_model_is_an_internal_error() {
        let e = typed::<Model>(json!("not a model"));
        assert!(matches!(e, Err(CapabilityError::Internal(_))), "{e:?}");
    }

    /// A setting that is not `<scene>.<setting>=<value>` is the caller's mistake, named.
    #[test]
    fn a_setting_that_is_not_one_is_refused_as_invalid_input() {
        let _alone = alone();
        let (_repo, app) = loaded();
        let frame = json!({ "bus": false, "width": 40, "height": 12, "set": "nonsense" });
        let e = app.context.execute("saver.frame", frame);
        assert!(
            matches!(&e, Err(CapabilityError::InvalidInput(m)) if m.contains("nonsense")),
            "{e:?}"
        );
    }

    /// No more than [`READINGS`] readings are kept: a new one takes the place of the oldest.
    #[test]
    fn a_new_reading_takes_the_place_of_the_oldest_when_all_are_kept() {
        let _alone = alone();
        let (_repo, app) = loaded();
        let ctx = &app.context;
        let read = ctx.execute("saver.model", json!({ "bus": false }));
        let read: Model = typed(read.expect("a model")).expect("a model");
        let fake = |i: u64| -> Asked { (u64::MAX - i, None, Some(false)) };
        {
            let mut kept = RECENT.lock().unwrap_or_else(PoisonError::into_inner);
            for i in 0..READINGS as u64 {
                kept.push((fake(i), Instant::now(), read.clone()));
            }
        }
        recent(ctx, Some("rules.report".into()), Some(false)).expect("a model");
        let kept = RECENT.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(kept.len(), READINGS);
        assert!(
            kept.iter().all(|(of, _, _)| *of != fake(0)),
            "the oldest went"
        );
        let new = kept.last().map(|(of, _, _)| of.1.clone());
        assert_eq!(new, Some(Some("rules.report".to_string())));
    }

    #[test]
    fn the_module_projects_both_operations_to_http_and_mcp() {
        let m = module();
        let ids: Vec<_> = m
            .capabilities
            .iter()
            .map(|c| c.capability.id.as_str().to_string())
            .collect();
        assert_eq!(ids, ["saver.model", "saver.frame"]);
        for c in &m.capabilities {
            assert!(c.capability.exposure.http.is_some() && c.capability.exposure.mcp.is_some());
        }
    }
}
