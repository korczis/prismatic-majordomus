//! Scenes: the ways one model is drawn, and the director that cycles and cross-fades them.
//!
//! A scene is a file, not code in this crate: a definition under `capabilities/` that implements
//! [`contract`], with a script that answers one question — which marks stand where, at this
//! phase. It is asked anew for every frame and remembers nothing, so a frame is a function of the
//! model, the settings, the size, the seed and the phase, wherever it is drawn.
//!
//! The script places [`marks::Mark`]s and nothing more. The words, the numbers and the colours
//! belong to the thing a mark says it is `of`, and this host looks them up: a scene can be wrong
//! about where a failure is drawn, never about whether something failed.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rhai::Dynamic;
use serde_json::Value;

use super::canvas::Canvas;
use super::hud::ink;
use super::model::{Model, Verdict};
use crate::capability::contract::Contract;
use crate::capability::scripted::Scripted;
use crate::capability::CanonicalSchema;
use crate::script::{Kept, Limits};

mod marks;
mod view;

use marks::Mark;
use view::{Seen, View};

/// The contract's id.
pub(crate) const CONTRACT: &str = "saver.scene/v1";

/// Wall-clock time one frame's script may take; a scene that needs more is shown as broken
/// rather than as a stutter.
const DEADLINE: Duration = Duration::from_millis(60);

/// What a scene may do for one frame.
const LIMITS: Limits = Limits {
    operations: 250_000,
    call_levels: 16,
    expression_depth: 64,
    function_expression_depth: 32,
    // the engine counts everything inside a value, so these bound the whole model and the whole
    // answer: a few hundred strands of a handful of fields, 2048 marks of eight
    string_size: 1 << 18,
    array_size: 1 << 14,
    map_size: 1 << 16,
};

/// The frame a scene is asked for.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[schemars(rename = "SaverSceneFrame")]
pub(crate) struct Ask {
    /// Columns.
    pub(crate) width: usize,
    /// Rows.
    pub(crate) height: usize,
    /// Seconds of the scene's own time; a busy bus makes them shorter.
    pub(crate) phase: f64,
    /// Where marks are placed: the same seed, the same places. For `noise(seed, n)`.
    pub(crate) seed: i64,
}

/// What a scene is given, what it answers, and within what bounds.
pub(crate) fn contract() -> Contract {
    Contract {
        id: CONTRACT,
        about: "A way of drawing the saver's model: which marks stand where, frame by frame.",
        namespace: "saver-scene",
        host: "saver.frame",
        entry: "draw",
        arguments,
        output,
        limits: LIMITS,
        words: view::WORDS,
        fixtures,
    }
}

/// What `draw` is given. Derived once: every member and every page that shows one asks, and a
/// page derives no schema again.
fn arguments() -> Vec<(&'static str, CanonicalSchema)> {
    static ONCE: OnceLock<Vec<(&'static str, CanonicalSchema)>> = OnceLock::new();
    ONCE.get_or_init(|| {
        vec![
            ("model", CanonicalSchema::of::<View>()),
            ("config", settings()),
            ("frame", CanonicalSchema::of::<Ask>()),
        ]
    })
    .clone()
}

/// What `draw` answers, derived once as [`arguments`] is.
fn output() -> CanonicalSchema {
    static ONCE: OnceLock<CanonicalSchema> = OnceLock::new();
    ONCE.get_or_init(CanonicalSchema::of::<Vec<Mark>>).clone()
}

/// A scene's settings: whatever its definition declares.
fn settings() -> CanonicalSchema {
    CanonicalSchema {
        name: None,
        schema: serde_json::json!({ "type": "object", "description": "The values of the definition's config." }),
    }
}

/// The models and sizes every scene is tested and timed with: nothing read yet, an ordinary
/// answer, and more than a screen can hold.
fn fixtures() -> Vec<(&'static str, Vec<Value>)> {
    let of = |model: &Model, width, height, phase| {
        let ask = Ask {
            width,
            height,
            phase,
            seed: 7,
        };
        vec![
            serde_json::json!(View::of(model, &Seen::default(), 0.0)),
            serde_json::json!({}),
            serde_json::json!(ask),
        ]
    };
    vec![
        ("waiting", of(&Model::waiting("reading"), 80, 20, 0.0)),
        ("small", of(&Model::sample(6), 40, 8, 3.3)),
        ("ordinary", of(&Model::sample(40), 120, 32, 12.5)),
        ("large", of(&Model::sample(512), 320, 116, 1000.25)),
    ]
}

/// Scenes with their settings, in the order they are cycled.
pub(crate) type Set = [(Arc<Scripted>, Value)];

/// One scene, ready to draw.
struct Scene {
    scripted: Arc<Scripted>,
    kept: Kept,
    config: Dynamic,
    /// Why it cannot draw; kept, so a broken scene is not run thirty times a second.
    broken: Option<String>,
}

impl Scene {
    fn new(scripted: &Arc<Scripted>, config: &Value) -> Self {
        Scene {
            kept: scripted.program.keep(&LIMITS, DEADLINE),
            config: rhai::serde::to_dynamic(config).unwrap_or_default(),
            scripted: Arc::clone(scripted),
            broken: None,
        }
    }

    fn marks(&mut self, view: &Dynamic, ask: &Ask) -> Result<Vec<Mark>, String> {
        if let Some(reason) = &self.broken {
            return Err(reason.clone());
        }
        let args = vec![view.clone(), self.config.clone(), frame(ask)];
        let file = &self.scripted.program.file;
        let answer = self.kept.call("draw", args).map_err(|e| e.to_string());
        let marks = answer.and_then(|value| {
            rhai::serde::from_dynamic::<Vec<Mark>>(&value).map_err(|e| format!("{file}: {e}"))
        });
        self.broken = marks.as_ref().err().cloned();
        marks
    }
}

/// The frame as a script reads it: the map `rhai::serde` makes of an [`Ask`], built by hand
/// because nothing in it can fail to convert.
fn frame(ask: &Ask) -> Dynamic {
    let mut map = rhai::Map::new();
    map.insert("width".into(), Dynamic::from_int(ask.width as i64));
    map.insert("height".into(), Dynamic::from_int(ask.height as i64));
    map.insert("phase".into(), Dynamic::from_float(ask.phase));
    map.insert("seed".into(), Dynamic::from_int(ask.seed));
    Dynamic::from_map(map)
}

/// How long a cross-fade takes, in seconds.
const FADE: f32 = 2.5;

/// Cycles the scenes, cross-fading from one to the next.
pub(crate) struct Director {
    scenes: Vec<Scene>,
    current: usize,
    /// The scene fading in, and how far, in `[0, 1]`.
    next: Option<(usize, f32)>,
    /// Seconds in the current scene.
    held: f32,
    /// Seconds a scene is held before the next fades in; `0` holds one scene.
    pub(crate) cycle: f32,
    w: usize,
    h: usize,
    /// Seconds of the scenes' own time.
    pub(crate) phase: f64,
    seed: i64,
    model: Model,
    seen: Seen,
    view: Dynamic,
}

impl Director {
    /// A director over `scenes`, each with its settings, starting at the named one. An unknown name
    /// is refused, naming the ones there are.
    pub(crate) fn new(
        scenes: &Set,
        start: Option<&str>,
        cycle: f32,
        (w, h): (usize, usize),
        seed: u64,
    ) -> Result<Self, String> {
        if scenes.is_empty() {
            return Err(format!(
                "no scene: nothing under capabilities/ implements {CONTRACT}"
            ));
        }
        let current = match start {
            None => 0,
            Some(name) => scenes
                .iter()
                .position(|(s, _)| s.name() == name)
                .ok_or_else(|| {
                    let names: Vec<_> = scenes.iter().map(|(s, _)| s.name()).collect();
                    format!("no scene {name:?}; there is {}", names.join(", "))
                })?,
        };
        let mut director = Director {
            scenes: scenes.iter().map(|(s, c)| Scene::new(s, c)).collect(),
            current,
            next: None,
            held: 0.0,
            cycle,
            w,
            h,
            phase: 0.0,
            seed: (seed >> 1) as i64,
            model: Model::default(),
            seen: Seen::default(),
            view: Dynamic::UNIT,
        };
        director.look();
        Ok(director)
    }

    /// The scene being shown (the incoming one once it is more than half in): its name, its
    /// caption, its position and how many there are.
    pub(crate) fn showing(&self) -> (&str, String, usize, usize) {
        let i = match self.next {
            Some((n, t)) if t >= 0.5 => n,
            _ => self.current,
        };
        let s = &self.scenes[i].scripted;
        let caption = format!(
            "{}: {}",
            s.name(),
            view::caption(&s.definition.description, &self.model)
        );
        (s.name(), caption, i, self.scenes.len())
    }

    pub(crate) fn resize(&mut self, w: usize, h: usize) {
        (self.w, self.h) = (w, h);
    }

    /// The model the next frames draw.
    pub(crate) fn model(&mut self, model: &Model) {
        self.model = model.clone();
        self.seen.model(model, self.phase);
        for s in &mut self.scenes {
            s.broken = None;
        }
        self.look();
    }

    fn look(&mut self) {
        let view = View::of(&self.model, &self.seen, self.phase);
        self.view = rhai::serde::to_dynamic(view).unwrap_or_default();
    }

    /// Fade to the scene `by` steps away (`1` the next, `-1` the previous).
    pub(crate) fn turn(&mut self, by: isize) {
        let n = self.scenes.len() as isize;
        let from = self.next.map_or(self.current, |(i, _)| i);
        self.go((from as isize + by).rem_euclid(n) as usize);
    }

    /// Fade to the scene at `index`, if there is one.
    pub(crate) fn go(&mut self, index: usize) {
        if index >= self.scenes.len() || self.next.is_some_and(|(i, _)| i == index) {
            return;
        }
        // a turn during a fade goes on from the scene coming in
        if let Some((incoming, _)) = self.next.take() {
            self.current = incoming;
        }
        if index != self.current {
            self.next = Some((index, 0.0));
            self.held = 0.0;
        }
    }

    /// `dt` seconds passed.
    pub(crate) fn step(&mut self, dt: f32) {
        self.phase += f64::from(dt * self.model.tempo);
        if self.seen.ageing(self.phase) {
            self.look();
        }
        if let Some((n, t)) = self.next {
            let t = t + dt / FADE;
            self.next = (t < 1.0).then_some((n, t));
            if self.next.is_none() {
                self.current = n;
                self.held = 0.0;
            }
        } else {
            self.held += dt;
            if self.cycle > 0.0 && self.held >= self.cycle {
                self.turn(1);
            }
        }
    }

    /// The frame: the current scene, cross-faded into the next while one comes in.
    pub(crate) fn draw(&mut self) -> Canvas {
        let a = self.one(self.current);
        match self.next {
            Some((n, t)) => Canvas::blend(&a, &self.one(n), t),
            None => a,
        }
    }

    fn one(&mut self, index: usize) -> Canvas {
        let mut out = Canvas::new(self.w, self.h);
        let ask = Ask {
            width: self.w,
            height: self.h,
            phase: self.phase,
            seed: self.seed,
        };
        let marks = self.scenes[index].marks(&self.view, &ask);
        let painted = marks.and_then(|m| marks::paint(&m, &self.model, &mut out));
        if let Err(reason) = painted {
            let hue = Verdict::Unknown.colour();
            out.text(2, self.h / 2, "this scene cannot be drawn:", ink(), 0.8);
            out.text(2, self.h / 2 + 1, &reason, hue, 0.9);
        }
        out
    }
}

/// The settings of a scene: its definition's defaults, with `changes` (`key=value`) over them, each
/// judged by the setting's own schema.
pub(crate) fn configure(scene: &Scripted, changes: &[(String, String)]) -> Result<Value, String> {
    let mut config = scene.config.clone();
    for (key, text) in changes {
        let name = scene.name();
        let Some(schema) = scene.definition.config.get(key) else {
            let known: Vec<_> = scene.definition.config.keys().map(String::as_str).collect();
            return Err(format!(
                "{name} has no setting {key:?}; it has {}",
                known.join(", ")
            ));
        };
        let value = match schema.get("type").and_then(Value::as_str) {
            Some("string") => Value::String(text.clone()),
            _ => serde_json::from_str(text)
                .map_err(|_| format!("{name}.{key}: {text:?} is not a value"))?,
        };
        // the schema compiled when the definition was read, so only the value can be refused
        jsonschema::validator_for(schema)
            .and_then(|v| v.validate(&value).map_err(|e| e.to_owned()))
            .map_err(|e| format!("{name}.{key}: {e}"))?;
        config[key.as_str()] = value;
    }
    Ok(config)
}

/// Every scene with its settings; `changes` are `<scene>.<key>=<value>`.
pub(crate) fn configured(
    scenes: &[Arc<Scripted>],
    changes: &[String],
) -> Result<Vec<(Arc<Scripted>, Value)>, String> {
    let mut of: std::collections::BTreeMap<&str, Vec<(String, String)>> = Default::default();
    for change in changes {
        let parts = change
            .split_once('=')
            .and_then(|(k, v)| Some((k.split_once('.')?, v)));
        let Some(((scene, key), value)) = parts else {
            return Err(format!("{change:?} is not <scene>.<setting>=<value>"));
        };
        if !scenes.iter().any(|s| s.name() == scene) {
            return Err(format!("{change:?}: no scene {scene:?}"));
        }
        of.entry(scene)
            .or_default()
            .push((key.into(), value.into()));
    }
    let each = scenes.iter().map(|s| {
        let changes = of.remove(s.name()).unwrap_or_default();
        Ok((Arc::clone(s), configure(s, &changes)?))
    });
    each.collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod director_tests {
    use super::*;
    use crate::capability::scripted;
    use crate::saver::model::Line;
    use crate::saver::testing::scenes;

    /// Scenes of a repository's own, each its name, the rest of its definition and its script;
    /// the directory is kept for as long as they are.
    fn own(scenes: &[(&str, &str, &str)]) -> (tempfile::TempDir, Vec<Arc<Scripted>>) {
        let dir = tempfile::tempdir().expect("a directory");
        let at = dir.path().join(scripted::REPOSITORY);
        std::fs::create_dir_all(&at).expect("created");
        for (name, rest, body) in scenes {
            let yaml = format!(
                "schema: capability/v1\nid: saver-scene.{name}\ntitle: A {name}\ndescription: A test\nimplements: saver.scene/v1\n{rest}"
            );
            std::fs::write(at.join(format!("{name}.yaml")), yaml).expect("written");
            std::fs::write(at.join(format!("{name}.rhai")), body).expect("written");
        }
        let builtin = crate::capability::builtin::all();
        let capabilities = builtin.iter().map(|e| &e.capability);
        let loaded = scripted::load(None, dir.path(), capabilities, true);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        (dir, loaded.scripted)
    }

    fn shipped(cycle: f32) -> Director {
        let all = configured(&scenes(), &[]).expect("the settings");
        let mut d = Director::new(&all, None, cycle, (80, 20), 1).expect("a director");
        d.model(&Model::sample(6));
        d
    }

    /// A director over no scene is refused, saying where scenes come from.
    #[test]
    fn a_director_of_no_scene_is_refused() {
        let none: Vec<(Arc<Scripted>, Value)> = Vec::new();
        let Err(e) = Director::new(&none, None, 0.0, (80, 20), 1) else {
            panic!("refused");
        };
        assert!(e.contains("no scene") && e.contains(CONTRACT), "{e}");
    }

    /// A scene that throws, or answers something that is not marks, is drawn as broken with its
    /// reason, and is not asked again until the model changes.
    #[test]
    fn a_broken_scene_says_why_and_is_not_asked_again() {
        let (_dir, own) = own(&[
            (
                "throws",
                "",
                r#"fn draw(m, c, f) { throw "no marks today" }"#,
            ),
            ("wrong", "", r#"fn draw(m, c, f) { [#{ mark: "nope" }] }"#),
            (
                "sized",
                "",
                r#"fn draw(m, c, f) { [#{ mark: "glyph", x: f.width - 1, y: f.height - 1, ink: "*", light: f.phase + 1.0 }] }"#,
            ),
        ]);
        let all = configured(&own, &[]).expect("the settings");
        for (name, reason) in [("throws", "no marks today"), ("wrong", "nope")] {
            // wide enough for the whole reason, which names the script's file
            let mut d = Director::new(&all, Some(name), 0.0, (400, 8), 1).expect("a director");
            let first = d.draw().plain();
            assert!(first.contains("this scene cannot be drawn:"), "{first}");
            assert!(first.contains(reason), "{name}: {first}");
            assert!(d.scenes[d.current].broken.is_some(), "{name}");
            assert_eq!(d.draw().plain(), first, "{name}: kept, not asked again");
            d.model(&Model::sample(6));
            assert!(d.scenes[d.current].broken.is_none(), "{name}");
        }
        // the frame is given as numbers a script can count with
        let mut d = Director::new(&all, Some("sized"), 0.0, (10, 5), 1).expect("a director");
        let lit: Vec<_> = d.draw().lit_cells().map(|(x, y, c)| (x, y, c.ch)).collect();
        assert_eq!(lit, [(9, 4, '*')]);
    }

    /// A fade that has run its length leaves the incoming scene current.
    #[test]
    fn a_fade_ends_in_the_scene_that_came_in() {
        let mut d = shipped(0.0);
        d.turn(1);
        d.step(FADE + 0.5);
        assert_eq!((d.current, d.next), (1, None));
        assert_eq!(d.held, 0.0);
    }

    /// A cycling director turns to the next scene once one has been held its cycle.
    #[test]
    fn a_held_scene_turns_once_its_cycle_is_over() {
        let mut d = shipped(1.0);
        d.step(0.5);
        assert_eq!(d.next, None);
        d.step(0.6);
        assert_eq!(d.next.map(|(i, _)| i), Some(1));
    }

    /// Going to a scene there is not, to the one already coming in, or to the one shown, changes
    /// nothing.
    #[test]
    fn going_nowhere_new_changes_nothing() {
        let mut d = shipped(0.0);
        d.go(99);
        assert_eq!((d.current, d.next), (0, None));
        d.go(0);
        assert_eq!((d.current, d.next), (0, None));
        d.go(1);
        d.step(0.5);
        let coming = d.next;
        d.go(1);
        assert_eq!((d.current, d.next), (0, coming));
    }

    /// News that grows old while the scenes run is looked at again, so it stops falling.
    #[test]
    fn news_that_grows_old_is_looked_at_again() {
        let line = |text: &str| Line {
            text: text.into(),
            verdict: Verdict::Signal,
        };
        let mut model = Model {
            ticker: vec![line("old")],
            ..Model::sample(6)
        };
        let all = configured(&scenes(), &[]).expect("the settings");
        let mut d = Director::new(&all, None, 0.0, (80, 20), 1).expect("a director");
        d.model(&model);
        model.ticker.insert(0, line("new"));
        d.model(&model);
        let news = |d: &Director| {
            rhai::serde::from_dynamic::<View>(&d.view)
                .expect("a view")
                .signals
                .len()
        };
        assert_eq!(news(&d), 1);
        d.step(25.0);
        assert_eq!(news(&d), 0);
    }

    /// A setting whose schema says it is a string takes the text as it is written.
    #[test]
    fn a_string_setting_takes_the_text_as_written() {
        let rest = "config:\n  word:\n    title: A word\n    type: string\n    maxLength: 8\n    default: rain\n";
        let (_dir, own) = own(&[("said", rest, "fn draw(m, c, f) { [] }")]);
        let set = configured(&own, &["said.word=snow 1".to_string()]).expect("admitted");
        assert_eq!(set[0].1["word"], serde_json::json!("snow 1"));
        let Err(e) = configured(&own, &["said.word=a long word".to_string()]) else {
            panic!("refused");
        };
        assert!(e.starts_with("said.word: "), "{e}");
    }
}
