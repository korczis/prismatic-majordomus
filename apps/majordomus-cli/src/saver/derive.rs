//! The derivation: capability answers in, a [`Model`] out, through a Rhai script.
//!
//! Inference belongs in a script a reader can open, not in a renderer. The script is
//! `share/saver/derive.rhai` unless `--script` names another tracked file; it defines
//! `fn derive(sources, now)`, where `sources` maps each source's name to what reading it
//! came to (see [`super::sources`]) and `now` is the Unix time of the reading, and returns a
//! map the shape of [`Model`]. It runs in the crate's one sandbox ([`crate::script::engine`]):
//! no eval, no clock but `now`, no file, no network, and bounded work.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::model::Model;
use crate::script::{Kept, Limits, Program};

/// The script's path inside the share directory.
pub(crate) const SCRIPT: &str = "saver/derive.rhai";

/// A compiled derivation, ready to run as often as the sources change.
pub(crate) struct Derivation {
    kept: Kept,
}

/// How long one derivation may take.
const DEADLINE: Duration = Duration::from_secs(20);

impl Derivation {
    /// Compile the script at `path`.
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::compile(&text, &path.display().to_string())
    }

    /// Compile a script's text; `origin` names it in errors.
    pub(crate) fn compile(text: &str, origin: &str) -> Result<Self, String> {
        // a derivation walks answers that may hold thousands of objects: more work than an
        // automation script, still bounded
        let limits = Limits {
            operations: 50_000_000,
            ..Limits::default()
        };
        let program = Program::compile(origin, text, "derive", 2).map_err(|e| e.to_string())?;
        Ok(Derivation {
            kept: Arc::new(program).keep(&limits, DEADLINE),
        })
    }

    /// Run `derive(sources, now)` and read its answer as a model.
    pub(crate) fn run(&self, sources: &Value, now: u64) -> Result<Model, String> {
        // every JSON value has a Rhai value, numbers past an integer as floats
        let input = rhai::serde::to_dynamic(sources).unwrap_or_default();
        let args = vec![input, rhai::Dynamic::from_int(now as i64)];
        let out = self.kept.call("derive", args).map_err(|e| e.to_string())?;
        let value: Value = rhai::serde::from_dynamic(&out).map_err(said)?;
        Model::from_value(value)
    }
}

/// What the engine said when a value would not cross between JSON and Rhai.
fn said(e: Box<rhai::EvalAltResult>) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saver::model::Verdict;
    use serde_json::json;

    /// The script the distribution ships, as the tests read it.
    fn shipped() -> Derivation {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../share")
            .join(SCRIPT);
        Derivation::load(&path).expect("the shipped derivation compiles")
    }

    fn overview() -> Value {
        json!({
            "status": "warn",
            "questions": [{
                "id": "broken", "title": "What is broken?", "status": "warn",
                "cards": [
                    { "id": "blocked", "title": "Blocked issues", "value": 524, "status": "warn",
                      "detail": "524 issues wait on another" },
                    { "id": "health", "title": "Health", "value": "unknown", "status": "unknown",
                      "detail": "peers could not be asked" },
                    { "id": "errors", "title": "Worktree errors", "value": 0, "status": "ok" }
                ]
            }]
        })
    }

    #[test]
    fn every_strand_and_band_is_read_out_of_an_answer_with_the_answers_verdict() {
        let sources = json!({
            "dashboard.overview": { "state": "ok", "answer": overview(), "read_at": 3600, "took_ms": 120 },
            "monitor.stream": { "state": "unavailable", "error": "no running server" },
        });
        let model = shipped().run(&sources, 3700).expect("a model");
        let blocked = model
            .strands
            .iter()
            .find(|s| s.text.contains("Blocked issues"))
            .expect("the card is a strand");
        assert_eq!(blocked.verdict, Verdict::Warn);
        assert!(blocked.text.contains("524"));
        assert!(blocked.origin.starts_with("dashboard.overview"));
        let health = model
            .strands
            .iter()
            .find(|s| s.text.contains("Health"))
            .unwrap();
        assert_eq!(health.verdict, Verdict::Unknown, "unknown stays unknown");
        // every word of every strand is in the answer it names
        let text = overview().to_string();
        for s in model
            .strands
            .iter()
            .filter(|s| s.origin.starts_with("dashboard"))
        {
            for word in s.text.split_whitespace().filter(|w| w.len() > 3) {
                let word = word.trim_matches(|c: char| !c.is_alphanumeric());
                assert!(
                    word.is_empty() || text.contains(word) || s.origin.contains(word),
                    "'{word}' of '{}' is not in the answer",
                    s.text
                );
            }
        }
        let band = model
            .bands
            .iter()
            .find(|b| b.label.contains("Blocked"))
            .unwrap();
        assert_eq!((band.value, band.verdict), (524.0, Verdict::Warn));
        // the worst word the sources used, unknown above warn as the overview ranks them
        assert_eq!(model.mood, Verdict::Unknown);
        // a missing bus is said, not drawn as calm
        assert!(model
            .provenance
            .iter()
            .any(|l| l.text.contains("monitor.stream") && l.verdict == Verdict::Unknown));
    }

    #[test]
    fn the_bus_becomes_the_ticker_the_wave_and_the_tempo() {
        let now = 10_000u64;
        let signals: Vec<Value> = (0..30)
            .map(|i| {
                json!({ "at": now - i * 20, "source": "github", "kind": "pr_merged",
                        "severity": if i == 0 { "action" } else { "info" },
                        "summary": format!("#{} merged", 3600 + i) })
            })
            .collect();
        let sources = json!({
            "monitor.stream": { "state": "ok", "signals": signals, "read_at": now, "took_ms": 9 },
        });
        let model = shipped().run(&sources, now).unwrap();
        assert!(model.ticker[0].text.contains("#3600 merged"));
        assert_eq!(model.ticker[0].verdict, Verdict::Fail, "an action is red");
        assert_eq!(model.ticker[1].verdict, Verdict::Signal);
        assert_eq!(model.wave.len(), 60);
        assert_eq!(
            model.wave.iter().sum::<f64>(),
            30.0,
            "the wave counts the signals"
        );
        assert!(model.tempo > 1.0, "a busy bus is a faster tempo");
        assert!(model
            .bands
            .iter()
            .any(|b| b.label == "pr_merged" && b.value == 30.0));
    }

    #[test]
    fn a_script_without_derive_is_an_error_not_a_blank_screen() {
        let e = Derivation::compile("fn other() { 1 }", "test").err();
        assert!(e.is_some_and(|e| e.contains("derive")));
        assert!(Derivation::compile("fn derive(", "test").is_err());
    }

    /// A derivation that returns what JSON cannot carry, a function pointer, is an error that
    /// says so, not a model.
    #[test]
    fn an_answer_json_cannot_carry_is_an_error() {
        let d = Derivation::compile("fn derive(s, n) { #{ mood: Fn(\"derive\") } }", "test");
        let e = d.unwrap().run(&json!({}), 0).unwrap_err();
        assert!(!e.is_empty());
        assert!(!e.contains("no model"), "{e}");
    }

    /// A derivation that returns something that is not a model's shape is refused by the model.
    #[test]
    fn an_answer_that_is_not_a_model_is_refused() {
        let d = Derivation::compile("fn derive(s, n) { 42 }", "test").unwrap();
        let e = d.run(&json!({}), 0).unwrap_err();
        assert!(e.starts_with("the derivation returned no model"), "{e}");
    }
}
