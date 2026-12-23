//! What a scene is given of the model: which things there are, how much each is and how it was
//! judged — and no words, because a scene does not write any.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::super::model::{Model, Verdict};

/// The most cards in the deck.
const DECK: usize = 256;

/// Seconds of phase a signal counts as news.
const NEWS: f64 = 20.0;

/// A thing a mark can be of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverSceneCard")]
pub(crate) struct Card {
    /// Its name, for a mark's `of`.
    pub(crate) of: String,
    /// Its source's verdict.
    pub(crate) verdict: Verdict,
    /// How many characters its text has.
    pub(crate) length: usize,
}

/// A number an answer carried.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverSceneNumber")]
pub(crate) struct Number {
    /// Its name, for a mark's `of`.
    pub(crate) of: String,
    /// Its source's verdict.
    pub(crate) verdict: Verdict,
    /// The number.
    pub(crate) value: f64,
    /// Its height in `[0, 1]`: a logarithmic scale against the largest, so 3 and 500 are both seen.
    pub(crate) level: f64,
    /// How many characters the number takes.
    pub(crate) width: usize,
}

/// An event that arrived while the saver was running.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverSceneSignal")]
pub(crate) struct Signal {
    /// Its name, for a mark's `of`.
    pub(crate) of: String,
    /// Its verdict.
    pub(crate) verdict: Verdict,
    /// How many characters its text has.
    pub(crate) length: usize,
    /// The phase it arrived at.
    pub(crate) since: f64,
}

/// The model as a scene sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverSceneModel")]
pub(crate) struct View {
    /// The worst verdict there is.
    pub(crate) mood: Verdict,
    /// The answers' texts, dealt by weight: a thing that weighs twice as much is there twice as
    /// often, so any even choice from the deck is a fair one. At most 256.
    pub(crate) deck: Vec<Card>,
    /// The numbers, largest lists cut at 64.
    pub(crate) bands: Vec<Number>,
    /// The series, each sample in `[0, 1]` of its range, oldest first.
    pub(crate) wave: Vec<f64>,
    /// The part of the whole each verdict holds; only the ones that hold some.
    pub(crate) shares: BTreeMap<String, f64>,
    /// The news, newest first; what the bus already held at the start is not news.
    pub(crate) signals: Vec<Signal>,
}

/// The most bands a scene is given.
const BANDS: usize = 64;

impl View {
    pub(crate) fn of(model: &Model, seen: &Seen, phase: f64) -> Self {
        let largest = model.bands.iter().map(|b| b.value).fold(0.0, f64::max);
        let (lo, hi) = range(&model.wave);
        let shares = Verdict::ALL.iter().zip(model.shares());
        View {
            mood: model.mood,
            deck: deck(model),
            bands: model
                .bands
                .iter()
                .take(BANDS)
                .enumerate()
                .map(|(i, b)| Number {
                    of: format!("band:{i}"),
                    verdict: b.verdict,
                    value: b.value,
                    level: level(b.value, largest),
                    width: figure(b.value).len(),
                })
                .collect(),
            wave: model
                .wave
                .iter()
                .map(|v| if hi > lo { (v - lo) / (hi - lo) } else { 0.5 })
                .collect(),
            shares: shares
                .filter(|(_, s)| *s > 0.0)
                .map(|(v, s)| (v.word().to_string(), f64::from(s)))
                .collect(),
            signals: model
                .ticker
                .iter()
                .enumerate()
                .filter_map(|(i, line)| {
                    let since = *seen.arrived.get(&line.text)?.as_ref()?;
                    (phase - since < NEWS).then(|| Signal {
                        of: format!("signal:{i}"),
                        verdict: line.verdict,
                        length: line.text.chars().count(),
                        since,
                    })
                })
                .collect(),
        }
    }
}

/// The strands dealt by weight: each takes cards as its share of the whole grows past what it
/// holds, so the deck is even from its first card to its last.
fn deck(model: &Model) -> Vec<Card> {
    let weights: Vec<f64> = model
        .strands
        .iter()
        .map(|s| f64::from(s.weight.max(0.01)))
        .collect();
    let total: f64 = weights.iter().sum();
    let cards = if weights.len() < 2 {
        weights.len()
    } else {
        DECK
    };
    let mut credit = vec![0.0; weights.len()];
    let mut out = Vec::with_capacity(cards);
    for _ in 0..cards {
        for (c, w) in credit.iter_mut().zip(&weights) {
            *c += w / total;
        }
        let richest = (0..credit.len()).fold(0, |a, b| if credit[b] > credit[a] { b } else { a });
        credit[richest] -= 1.0;
        let s = &model.strands[richest];
        out.push(Card {
            of: format!("strand:{richest}"),
            verdict: s.verdict,
            length: s.text.chars().count(),
        });
    }
    out
}

/// A number's height in `[0, 1]`.
pub(super) fn level(value: f64, largest: f64) -> f64 {
    if largest <= 0.0 || value <= 0.0 {
        return 0.0;
    }
    (1.0 + value).ln() / (1.0 + largest).ln()
}

/// A number, as it is written on the screen.
pub(super) fn figure(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// The range a series is drawn in: from zero, or from below it.
pub(super) fn range(wave: &[f64]) -> (f64, f64) {
    let lo = wave.iter().copied().fold(0.0, f64::min);
    (lo, wave.iter().copied().fold(lo, f64::max))
}

/// When each line of the bus was first seen; nothing, for what was there at the start.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    arrived: BTreeMap<String, Option<f64>>,
    started: bool,
}

impl Seen {
    pub(crate) fn model(&mut self, model: &Model, phase: f64) {
        let now = self.started.then_some(phase);
        let mut arrived = BTreeMap::new();
        for line in &model.ticker {
            let known = self.arrived.get(&line.text).copied();
            arrived.insert(line.text.clone(), known.unwrap_or(now));
        }
        // a page of the bus that never came says nothing about what is new on the next
        if !model.ticker.is_empty() {
            self.arrived = arrived;
            self.started = true;
        }
    }

    /// Whether some news has grown old since it was last asked.
    pub(crate) fn ageing(&mut self, phase: f64) -> bool {
        let mut aged = false;
        for since in self.arrived.values_mut() {
            if since.is_some_and(|s| phase - s >= NEWS) {
                *since = None;
                aged = true;
            }
        }
        aged
    }
}

/// The words a caption may ask for, in braces.
pub(super) const WORDS: &[&str] = &["strands", "bands", "shares", "wave"];

/// A scene's description with the model's own facts in the places it left for them.
pub(super) fn caption(description: &str, model: &Model) -> String {
    let mut text = description.split_whitespace().collect::<Vec<_>>().join(" ");
    for word in WORDS {
        let place = format!("{{{word}}}");
        if !text.contains(&place) {
            continue;
        }
        let fact = match *word {
            "strands" => model.strands.len().to_string(),
            "bands" => model.bands.len().to_string(),
            "shares" => {
                let shares = Verdict::ALL.iter().zip(model.shares());
                let held = shares.filter(|(_, s)| *s > 0.0);
                let parts: Vec<_> = held
                    .map(|(v, s)| format!("{} {:.0}%", v.word(), s * 100.0))
                    .collect();
                parts.join(" ")
            }
            _ if model.wave.is_empty() => "no series was read".to_string(),
            _ => {
                let (lo, hi) = range(&model.wave);
                let n = model.wave.len();
                format!("{} ({n} samples, {lo:.0}..{hi:.0})", model.wave_label)
            }
        };
        text = text.replace(&place, &fact);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole number is written without a point and any other with one decimal.
    #[test]
    fn a_figure_has_a_decimal_only_when_it_needs_one() {
        assert_eq!(figure(3.0), "3");
        assert_eq!(figure(2.5), "2.5");
        assert_eq!(figure(-0.5), "-0.5");
    }

    /// A caption counts the bands, and says so when no series was read rather than drawing one.
    #[test]
    fn a_caption_counts_the_bands_and_names_a_missing_series() {
        let model = Model::sample(6);
        assert_eq!(caption("{bands}  bands", &model), "6 bands");
        let none = Model::default();
        assert_eq!(
            caption("{wave}; a grid", &none),
            "no series was read; a grid"
        );
        assert_eq!(caption("no places", &none), "no places");
    }
}
