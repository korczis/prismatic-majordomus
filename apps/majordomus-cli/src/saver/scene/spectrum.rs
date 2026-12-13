//! Spectrum: every band is a bar, as an equaliser draws a frequency.
//!
//! The bar's height is the band's number on a logarithmic scale against the largest band,
//! so a count of 3 and one of 500 are both visible; it breathes around that height by a
//! little, at the tempo, and its peak cap falls slowly after it. The number itself is
//! printed on the bar and the label under it: the motion is decoration, the figures are not.

use super::super::canvas::Canvas;
use super::super::model::Model;
use super::super::rng::Rng;
use super::Scene;

/// The spectrum scene.
#[derive(Default)]
pub(crate) struct Spectrum {
    level: Vec<f32>,
    peak: Vec<f32>,
    t: f32,
    w: usize,
    h: usize,
}

/// The most bars drawn; the bands past it are left out, and the caption says how many.
const MOST: usize = 32;

/// A band's height in `[0, 1]`: its value on a log scale against the largest.
pub(crate) fn height(value: f64, largest: f64) -> f32 {
    if largest <= 0.0 || value <= 0.0 {
        return 0.0;
    }
    ((1.0 + value).ln() / (1.0 + largest).ln()) as f32
}

impl Scene for Spectrum {
    fn name(&self) -> &'static str {
        "spectrum"
    }

    fn caption(&self, model: &Model) -> String {
        let n = model.bands.len();
        let shown = n.min(MOST);
        format!("spectrum: {shown} of {n} numbers the answers carried, log scale, value on the bar, label under it")
    }

    fn resize(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
    }

    fn model(&mut self, model: &Model, _rng: &mut Rng) {
        let n = model.bands.len().min(MOST);
        self.level.resize(n, 0.0);
        self.peak.resize(n, 0.0);
    }

    fn step(&mut self, model: &Model, dt: f32, _rng: &mut Rng) {
        self.t += dt * model.tempo;
        let n = model.bands.len().min(MOST);
        if self.level.len() != n {
            self.level.resize(n, 0.0);
            self.peak.resize(n, 0.0);
        }
        let largest = model.bands.iter().map(|b| b.value).fold(0.0, f64::max);
        for (i, b) in model.bands.iter().take(n).enumerate() {
            let breath = 0.9 + 0.1 * (self.t * 2.3 + i as f32 * 0.7).sin();
            let target = height(b.value, largest) * breath;
            self.level[i] += (target - self.level[i]) * (dt * 5.0).min(1.0);
            self.peak[i] = (self.peak[i] - dt * 0.15).max(self.level[i]);
        }
    }

    fn draw(&self, model: &Model, out: &mut Canvas) {
        let n = self.level.len();
        if n == 0 || self.w < 8 || self.h < 6 {
            let hue = super::super::model::Verdict::Unknown.rgb();
            out.text(
                2,
                self.h / 2,
                "no answer carried a number to draw",
                hue,
                0.8,
            );
            return;
        }
        let top = 1;
        let base = self.h.saturating_sub(3); // the row under the bars holds the labels
        let room = base.saturating_sub(top) as f32;
        let slot = (self.w.saturating_sub(2) / n).max(2);
        let bar = (slot - 1).max(1);
        for (i, b) in model.bands.iter().take(n).enumerate() {
            let hue = b.verdict.rgb();
            let x0 = 1 + i * slot;
            let rows = (self.level[i] * room).round() as usize;
            for r in 0..rows {
                let y = base - 1 - r;
                let lum = 0.35 + 0.65 * (r as f32 + 1.0) / room.max(1.0);
                let ch = if r + 1 == rows { '=' } else { '#' };
                for x in x0..x0 + bar {
                    out.put(x, y, ch, hue, lum);
                }
            }
            if rows == 0 {
                // a zero is a measured value too: a floor, not an absence
                for x in x0..x0 + bar {
                    out.put(x, base - 1, '_', hue, 0.45);
                }
            }
            let peak_row = (self.peak[i] * room).round() as usize;
            if peak_row > 0 {
                for x in x0..x0 + bar {
                    out.glow(x, base - peak_row.min(base), '-', hue, 1.0);
                }
            }
            let figure = if b.value.fract() == 0.0 {
                format!("{}", b.value as i64)
            } else {
                format!("{:.1}", b.value)
            };
            let fy = base.saturating_sub(rows + 1).max(top);
            out.text(x0, fy, &clip(&figure, bar), hue, 0.95);
            out.text(x0, base + 1, &clip(&b.label, bar), hue, 0.6);
        }
    }
}

/// At most `n` characters.
fn clip(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_are_logarithmic_and_bounded() {
        assert_eq!(height(0.0, 100.0), 0.0);
        assert_eq!(height(100.0, 100.0), 1.0);
        let small = height(3.0, 500.0);
        assert!(
            small > 0.2 && small < 0.3,
            "a small count stays visible: {small}"
        );
    }
}
