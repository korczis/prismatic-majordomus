//! Plasma: the demoscene's field of interfering waves, coloured by the verdicts' shares.
//!
//! The field's shape is pure decoration and says so. Its colour is not: the field is cut at
//! its own quantiles, so each verdict holds the share of the screen its strands hold of the
//! model's weight — a model that is a quarter `unknown` is a quarter grey, wherever the
//! waves carry it. The glyph is the field's density on an ASCII ramp, and the tempo is its
//! speed.

use super::super::canvas::Canvas;
use super::super::model::{Model, Verdict};
use super::super::rng::Rng;
use super::{ramp, Scene};

/// The plasma scene.
#[derive(Default)]
pub(crate) struct Plasma {
    t: f32,
    w: usize,
    h: usize,
}

/// The field at a cell, in `[0, 1]`.
fn field(x: f32, y: f32, t: f32, w: f32, h: f32) -> f32 {
    let y = y * 2.0; // a cell is twice as tall as it is wide
    let (cx, cy) = (
        x - w / 2.0 + (t * 0.3).sin() * w / 4.0,
        y - h + (t * 0.4).cos() * h / 2.0,
    );
    let v = (x * 0.09 + t).sin()
        + (y * 0.13 - t * 1.3).sin()
        + ((x + y) * 0.06 + t * 0.7).sin()
        + ((cx * cx + cy * cy).sqrt() * 0.11 - t * 1.1).sin();
    (v / 4.0 + 1.0) / 2.0
}

impl Scene for Plasma {
    fn name(&self) -> &'static str {
        "plasma"
    }

    fn caption(&self, model: &Model) -> String {
        let shares = model.shares();
        let parts: Vec<String> = Verdict::ALL
            .iter()
            .zip(shares)
            .filter(|(_, s)| *s > 0.0)
            .map(|(v, s)| format!("{} {:.0}%", v.word(), s * 100.0))
            .collect();
        format!(
            "plasma: the shape is decoration; each colour's area is its verdict's share of {} strands: {}",
            model.strands.len(),
            parts.join(" ")
        )
    }

    fn resize(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
    }

    fn model(&mut self, _model: &Model, _rng: &mut Rng) {}

    fn step(&mut self, model: &Model, dt: f32, _rng: &mut Rng) {
        self.t += dt * 0.8 * model.tempo;
    }

    fn draw(&self, model: &Model, out: &mut Canvas) {
        let (w, h) = (self.w, self.h);
        if w == 0 || h == 0 {
            return;
        }
        let mut values: Vec<f32> = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                values.push(field(x as f32, y as f32, self.t, w as f32, h as f32));
            }
        }
        // the cut points: the field's own quantiles at the cumulative shares
        let mut sorted = values.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let mut cuts = Vec::new();
        let mut cumulative = 0.0;
        for share in model.shares() {
            cumulative += share;
            let i = ((cumulative * sorted.len() as f32) as usize).min(sorted.len() - 1);
            cuts.push(sorted[i]);
        }
        for y in 0..h {
            for x in 0..w {
                let v = values[y * w + x];
                let band = cuts.iter().position(|c| v <= *c).unwrap_or(4);
                // a verdict with no share has no cut of its own: step past empty bands
                let verdict = Verdict::ALL
                    .iter()
                    .zip(model.shares())
                    .skip(band)
                    .find(|(_, s)| *s > 0.0)
                    .map(|(v, _)| *v)
                    .unwrap_or(Verdict::Unknown);
                let shade = (v * 1.6 - 0.3).clamp(0.0, 1.0);
                let ch = ramp(shade);
                if ch != ' ' {
                    out.put(x, y, ch, verdict.rgb(), 0.25 + 0.6 * shade);
                }
            }
        }
    }
}
