//! Rain: every column is a strand of an answer, and a drop spells it downward.
//!
//! A column belongs to one strand, chosen by weight, so a `fail` earns three columns for an
//! `ok`'s one. A drop falls at a speed its verdict sets — a failure hurries, an unknown
//! drifts — times the model's tempo, and writes the strand's next character in each row it
//! reaches, so reading a column top to bottom reads the answer. An event on the bus that
//! was not there at the last reading falls once, bright, wherever it lands.

use std::collections::BTreeSet;

use super::super::canvas::Canvas;
use super::super::model::{Model, Verdict};
use super::super::rng::Rng;
use super::Scene;

/// A falling run of one strand's text.
#[derive(Debug, Clone)]
struct Drop {
    x: usize,
    /// The row the head has reached, fractional.
    y: f32,
    /// Rows per second.
    speed: f32,
    chars: Vec<char>,
    /// The next character to write.
    pos: usize,
    verdict: Verdict,
    /// The last row written.
    row: isize,
}

/// The rain scene.
#[derive(Default)]
pub(crate) struct Rain {
    trail: Canvas,
    drops: Vec<Drop>,
    /// The strand each column belongs to.
    columns: Vec<usize>,
    /// The bus lines already seen, so each falls once.
    seen: BTreeSet<String>,
    /// Bus lines waiting to fall.
    fresh: Vec<(String, Verdict)>,
    started: bool,
}

/// Rows per second, by verdict, before the tempo.
fn pace(v: Verdict) -> f32 {
    match v {
        Verdict::Fail => 22.0,
        Verdict::Warn => 16.0,
        Verdict::Ok => 12.0,
        Verdict::Signal => 26.0,
        Verdict::Unknown => 8.0,
    }
}

impl Rain {
    fn assign(&mut self, model: &Model, rng: &mut Rng) {
        let total: f32 = model.strands.iter().map(|s| s.weight.max(0.01)).sum();
        self.columns = (0..self.trail.w)
            .map(|_| {
                let mut pick = rng.unit() * total;
                for (i, s) in model.strands.iter().enumerate() {
                    pick -= s.weight.max(0.01);
                    if pick <= 0.0 {
                        return i;
                    }
                }
                model.strands.len().saturating_sub(1)
            })
            .collect();
    }

    fn spawn(&mut self, x: usize, text: &str, verdict: Verdict, tempo: f32, rng: &mut Rng) {
        let chars: Vec<char> = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if chars.is_empty() {
            return;
        }
        let pos = if verdict == Verdict::Signal {
            0
        } else {
            rng.below(chars.len())
        };
        let y = -(rng.unit() * self.trail.h as f32 * 0.5);
        self.drops.push(Drop {
            x,
            y,
            speed: pace(verdict) * tempo * (0.7 + rng.unit() * 0.6),
            chars,
            pos,
            verdict,
            row: y.floor() as isize,
        });
    }
}

impl Scene for Rain {
    fn name(&self) -> &'static str {
        "rain"
    }

    fn caption(&self, model: &Model) -> String {
        format!(
            "rain: each column spells one of {} strands read out of the answers, top to bottom, in its source's verdict",
            model.strands.len()
        )
    }

    fn resize(&mut self, w: usize, h: usize) {
        self.trail = Canvas::new(w, h);
        self.drops.clear();
        self.columns.clear();
    }

    fn model(&mut self, model: &Model, rng: &mut Rng) {
        self.assign(model, rng);
        for line in &model.ticker {
            if self.seen.insert(line.text.clone()) && self.started {
                self.fresh.push((line.text.clone(), line.verdict));
            }
        }
        self.started = true;
    }

    fn step(&mut self, model: &Model, dt: f32, rng: &mut Rng) {
        if self.trail.w == 0 || model.strands.is_empty() {
            return;
        }
        if self.columns.len() != self.trail.w {
            self.assign(model, rng);
        }
        self.trail.decay(0.06f32.powf(dt));
        let h = self.trail.h as isize;
        for d in &mut self.drops {
            d.y += d.speed * dt;
            let to = d.y.floor() as isize;
            while d.row < to {
                d.row += 1;
                let ch = d.chars[d.pos % d.chars.len()];
                d.pos += 1;
                if (0..h).contains(&d.row) && ch != ' ' {
                    self.trail
                        .put(d.x, d.row as usize, ch, d.verdict.rgb(), 1.0);
                }
            }
        }
        self.drops.retain(|d| d.row < h);
        // a column rains about once every two of its screen heights
        let rate = model.tempo / (self.trail.h.max(1) as f32 / 10.0) * 0.25;
        for x in 0..self.trail.w {
            if rng.unit() < rate * dt && self.drops.iter().filter(|d| d.x == x).count() < 2 {
                let s = &model.strands[self.columns[x].min(model.strands.len() - 1)];
                let (text, verdict) = (s.text.clone(), s.verdict);
                self.spawn(x, &text, verdict, model.tempo, rng);
            }
        }
        while let Some((text, verdict)) = self.fresh.pop() {
            let x = rng.below(self.trail.w);
            self.spawn(x, &text, verdict, model.tempo, rng);
        }
    }

    fn draw(&self, _model: &Model, out: &mut Canvas) {
        out.overlay(&self.trail);
    }
}
