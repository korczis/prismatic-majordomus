//! What a scene may draw: the model the derivation inferred from capability answers.
//!
//! The model is plain data. Every word in it came out of an answer (or out of the reason an
//! answer is missing), and every colour is a [`Verdict`] the source decided. A scene that
//! wants something the model does not carry has to ask the derivation for it, in Rhai, where
//! a reader can see it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use std::sync::OnceLock;

use super::canvas::{designed, Rgb};

/// The source's verdict on a thing, and so its colour. `Signal` is not a verdict at all: it
/// is an event on the bus, which happened and is neither good nor bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "SaverVerdict")]
pub enum Verdict {
    /// The source says it holds.
    Ok,
    /// The source names something worth looking at.
    Warn,
    /// The source says something refuses.
    Fail,
    /// The source could not answer, or said nothing this projection recognises.
    #[default]
    Unknown,
    /// An event: it happened.
    Signal,
}

impl Verdict {
    /// The verdict a word names; a word this projection does not know is `Unknown`, never `Ok`.
    pub(crate) fn parse(word: &str) -> Self {
        match word {
            "ok" => Verdict::Ok,
            "warn" => Verdict::Warn,
            "fail" => Verdict::Fail,
            "signal" => Verdict::Signal,
            _ => Verdict::Unknown,
        }
    }

    /// The word, as the sources spell it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Verdict::Ok => "ok",
            Verdict::Warn => "warn",
            Verdict::Fail => "fail",
            Verdict::Unknown => "unknown",
            Verdict::Signal => "signal",
        }
    }

    /// The status the design files the verdict under: a failure is `bad`, a thing nobody
    /// could judge is `neutral` and never painted as if it held, a signal is `info`.
    pub(crate) fn status(self) -> &'static str {
        match self {
            Verdict::Ok => "ok",
            Verdict::Warn => "warn",
            Verdict::Fail => "bad",
            Verdict::Unknown => "neutral",
            Verdict::Signal => "info",
        }
    }

    /// The colour of the verdict at full luminance: the text colour the design gives its
    /// status in the dark theme, because the saver draws light on black. Read once.
    pub(crate) fn colour(self) -> Rgb {
        static COLOURS: OnceLock<[Rgb; 5]> = OnceLock::new();
        let colours = COLOURS
            .get_or_init(|| Verdict::ALL.map(|v| designed(|d| d.status_fg(v.status(), true))));
        colours[Verdict::ALL
            .iter()
            .position(|v| *v == self)
            .unwrap_or_default()]
    }

    /// Every verdict, in the order a legend lists them.
    pub(crate) const ALL: [Verdict; 5] = [
        Verdict::Ok,
        Verdict::Warn,
        Verdict::Fail,
        Verdict::Unknown,
        Verdict::Signal,
    ];
}

/// A line of text from an answer, with the verdict it carries: the rain's columns spell it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverStrand")]
pub struct Strand {
    /// The text, as the answer worded it.
    pub(crate) text: String,
    /// Its source's verdict.
    #[serde(default)]
    pub(crate) verdict: Verdict,
    /// How many columns it earns, relative to the others.
    #[serde(default = "one")]
    pub(crate) weight: f32,
    /// Where it was read: a capability and a JSON pointer.
    #[serde(default)]
    pub(crate) origin: String,
}

/// A measured number with a label: the spectrum's bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverBand")]
pub struct Band {
    /// What was counted.
    pub(crate) label: String,
    /// The number the answer carried.
    pub(crate) value: f64,
    /// Its source's verdict.
    #[serde(default)]
    pub(crate) verdict: Verdict,
}

/// One line for the ticker: an event or a reading, with its verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverLine")]
pub struct Line {
    /// The text.
    pub(crate) text: String,
    /// Its verdict.
    #[serde(default)]
    pub(crate) verdict: Verdict,
}

/// Everything a scene may draw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, JsonSchema)]
#[schemars(rename = "SaverModel")]
pub struct Model {
    /// The worst verdict the derivation found, in the sources' own order.
    #[serde(default)]
    pub(crate) mood: Verdict,
    /// How lively the bus is: `1.0` is quiet, more is busier. Every scene's speed scales by it.
    #[serde(default = "one")]
    pub(crate) tempo: f32,
    /// Text with verdicts.
    #[serde(default)]
    pub(crate) strands: Vec<Strand>,
    /// Numbers with labels.
    #[serde(default)]
    pub(crate) bands: Vec<Band>,
    /// A sampled series, and what it is.
    #[serde(default)]
    pub(crate) wave: Vec<f64>,
    /// What the wave measures, in words.
    #[serde(default)]
    pub(crate) wave_label: String,
    /// The newest events first.
    #[serde(default)]
    pub(crate) ticker: Vec<Line>,
    /// One line per source: what was read, when, and how long it took, or why it was not.
    #[serde(default)]
    pub(crate) provenance: Vec<Line>,
}

fn one() -> f32 {
    1.0
}

/// The most of each list a model keeps: a derivation that returns more is cut, not refused.
const MOST: usize = 512;

impl Model {
    /// The model a derivation returned, read leniently: an unknown verdict word is
    /// `Unknown`, a missing list is empty, the tempo is kept within `[0.25, 4]`, and a list
    /// longer than [`MOST`] is cut.
    pub(crate) fn from_value(value: Value) -> Result<Self, String> {
        let mut model: Model = serde_json::from_value(normalise(value))
            .map_err(|e| format!("the derivation returned no model: {e}"))?;
        model.tempo = if model.tempo.is_finite() {
            model.tempo.clamp(0.25, 4.0)
        } else {
            1.0
        };
        model.strands.retain(|s| !s.text.trim().is_empty());
        model.strands.truncate(MOST);
        model.bands.retain(|b| b.value.is_finite());
        model.bands.truncate(MOST);
        model.wave.retain(|v| v.is_finite());
        model.wave.truncate(MOST * 8);
        model.ticker.truncate(MOST);
        model.provenance.truncate(32);
        Ok(model)
    }

    /// A made model of `n` things of every verdict: what scenes are tested and timed with.
    pub(crate) fn sample(n: usize) -> Self {
        let verdict = |i: usize| Verdict::ALL[i % 4];
        let line = |i: usize| Line {
            text: format!("event {i} on the bus"),
            verdict: Verdict::Signal,
        };
        Model {
            mood: Verdict::Warn,
            tempo: 1.0,
            strands: (0..n)
                .map(|i| Strand {
                    text: format!("thing {i}: measured {}", i * 37 % 101),
                    verdict: verdict(i),
                    weight: 1.0 + (i % 3) as f32,
                    origin: String::new(),
                })
                .collect(),
            bands: (0..n)
                .map(|i| Band {
                    label: format!("count {i}"),
                    value: (i * i * 7 % 997) as f64,
                    verdict: verdict(i),
                })
                .collect(),
            wave: (0..60).map(|i| f64::from(i * i % 23)).collect(),
            wave_label: "signals a minute".into(),
            ticker: (0..n.min(20)).map(line).collect(),
            provenance: vec![line(0)],
        }
    }

    /// The model before anything was read: one grey strand that says so.
    pub(crate) fn waiting(reason: &str) -> Self {
        Model {
            strands: vec![Strand {
                text: reason.to_string(),
                verdict: Verdict::Unknown,
                weight: 1.0,
                origin: String::new(),
            }],
            provenance: vec![Line {
                text: reason.to_string(),
                verdict: Verdict::Unknown,
            }],
            tempo: 1.0,
            ..Model::default()
        }
    }

    /// The share of the strands' weight each verdict holds, in [`Verdict::ALL`] order; all
    /// grey when there are none.
    pub(crate) fn shares(&self) -> [f32; 5] {
        let mut share = [0.0f32; 5];
        for s in &self.strands {
            let i = Verdict::ALL
                .iter()
                .position(|v| *v == s.verdict)
                .unwrap_or(3);
            share[i] += s.weight.max(0.0);
        }
        let total: f32 = share.iter().sum();
        if total <= 0.0 {
            return [0.0, 0.0, 0.0, 1.0, 0.0];
        }
        share.map(|s| s / total)
    }
}

/// Unknown verdict words become `"unknown"`, so a script that writes `"pending"` is read as
/// what it is rather than refused.
fn normalise(mut value: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(map) => {
                for (k, child) in map.iter_mut() {
                    if (k == "verdict" || k == "mood") && child.is_string() {
                        let word = Verdict::parse(child.as_str().unwrap_or_default()).word();
                        *child = Value::String(word.to_string());
                    } else {
                        walk(child);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut value);
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Every verdict is drawn in the colour the design gives its status in the dark theme, and
    /// no two verdicts share one: the saver chooses no colour of its own.
    #[test]
    fn a_verdict_is_drawn_in_its_status_colour_from_the_design() {
        let design = crate::design::DesignSystem::compiled().expect("the compiled design");
        for v in Verdict::ALL {
            let literal = design
                .status_fg(v.status(), true)
                .expect("a status the design declares");
            let [r, g, b] = crate::design::contrast::srgb8(&literal).expect("a colour");
            assert_eq!(v.colour(), Rgb(r, g, b), "{v:?}");
        }
        let mut colours: Vec<_> = Verdict::ALL.iter().map(|v| v.colour()).collect();
        colours.dedup();
        assert_eq!(colours.len(), Verdict::ALL.len());
        assert_ne!(super::super::hud::ink(), Rgb::default());
        assert_ne!(Rgb::white(), Rgb::default());
    }

    #[test]
    fn an_unrecognised_word_is_unknown_and_unknown_is_never_green() {
        assert_eq!(Verdict::parse("pending"), Verdict::Unknown);
        assert_eq!(Verdict::parse(""), Verdict::Unknown);
        assert_ne!(Verdict::Unknown.colour(), Verdict::Ok.colour());
        let model = Model::from_value(json!({
            "mood": "sparkly",
            "strands": [{ "text": "a", "verdict": "pending" }, { "text": "  " }],
            "tempo": 99.0,
        }))
        .expect("a model");
        assert_eq!(model.mood, Verdict::Unknown);
        assert_eq!(model.strands.len(), 1);
        assert_eq!(model.strands[0].verdict, Verdict::Unknown);
        assert_eq!(model.tempo, 4.0);
    }

    #[test]
    fn shares_are_the_weight_each_verdict_holds() {
        let model = Model::from_value(json!({ "strands": [
            { "text": "a", "verdict": "ok", "weight": 3.0 },
            { "text": "b", "verdict": "fail", "weight": 1.0 },
        ]}))
        .unwrap();
        assert_eq!(model.shares(), [0.75, 0.0, 0.25, 0.0, 0.0]);
        assert_eq!(Model::default().shares()[3], 1.0);
    }

    /// Something that is not a model's shape is refused with the reason, not read as an empty
    /// model.
    #[test]
    fn what_is_not_a_model_is_refused() {
        let e = Model::from_value(json!({ "strands": "not a list" })).unwrap_err();
        assert!(e.starts_with("the derivation returned no model: "), "{e}");
    }

    /// A tempo too large for the model's number becomes infinite, and an infinite tempo is
    /// read as the quiet one rather than clamped to the fastest.
    #[test]
    fn a_tempo_that_is_not_finite_is_the_quiet_one() {
        let model = Model::from_value(json!({ "tempo": 1e300 })).unwrap();
        assert_eq!(model.tempo, 1.0);
    }
}
