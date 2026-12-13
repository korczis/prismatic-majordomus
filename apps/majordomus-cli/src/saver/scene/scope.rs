//! Scope: the model's wave on a phosphor oscilloscope.
//!
//! A beam sweeps the screen left to right, plotting the wave stretched across the width and
//! scrolling slowly, so the trace moves while every point of it stays a sample. Behind it the
//! phosphor fades; the graticule is faint ink. The trace is the mood's colour, and the
//! caption says what the wave measures and its range.

use super::super::canvas::Canvas;
use super::super::hud::INK;
use super::super::model::Model;
use super::super::rng::Rng;
use super::Scene;

/// The scope scene.
#[derive(Default)]
pub(crate) struct Scope {
    phosphor: Canvas,
    /// The beam's column, fractional.
    beam: f32,
    /// How far the wave has scrolled, in samples.
    offset: f32,
    /// The row of the last column the beam drew.
    last: Option<usize>,
}

/// The wave's value at a fractional sample index, wrapping, linearly interpolated.
pub(crate) fn sample(wave: &[f64], at: f32) -> f64 {
    if wave.is_empty() {
        return 0.0;
    }
    let n = wave.len() as f32;
    let at = at.rem_euclid(n);
    let i = at.floor() as usize % wave.len();
    let j = (i + 1) % wave.len();
    let t = (at - at.floor()) as f64;
    wave[i] * (1.0 - t) + wave[j] * t
}

impl Scope {
    fn row(&self, model: &Model, x: usize) -> usize {
        let (lo, hi) = range(&model.wave);
        let w = self.phosphor.w.max(1) as f32;
        let n = model.wave.len().max(1) as f32;
        let v = sample(&model.wave, x as f32 / w * n + self.offset);
        let norm = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
        let h = self.phosphor.h;
        let span = h.saturating_sub(4).max(1) as f64;
        (h as f64 - 2.0 - norm * span)
            .round()
            .clamp(1.0, (h - 2) as f64) as usize
    }
}

fn range(wave: &[f64]) -> (f64, f64) {
    let lo = wave.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = wave.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() {
        (lo.min(0.0), hi)
    } else {
        (0.0, 0.0)
    }
}

impl Scene for Scope {
    fn name(&self) -> &'static str {
        "scope"
    }

    fn caption(&self, model: &Model) -> String {
        let (lo, hi) = range(&model.wave);
        format!(
            "scope: {} ({} samples, {lo:.0}..{hi:.0})",
            if model.wave_label.is_empty() {
                "no wave"
            } else {
                &model.wave_label
            },
            model.wave.len()
        )
    }

    fn resize(&mut self, w: usize, h: usize) {
        self.phosphor = Canvas::new(w, h);
        self.beam = 0.0;
        self.last = None;
    }

    fn model(&mut self, _model: &Model, _rng: &mut Rng) {}

    fn step(&mut self, model: &Model, dt: f32, _rng: &mut Rng) {
        let w = self.phosphor.w;
        if w == 0 || self.phosphor.h < 4 {
            return;
        }
        self.phosphor.decay(0.35f32.powf(dt));
        self.offset += dt * model.tempo * 0.6;
        let hue = model.mood.rgb();
        let from = self.beam as usize;
        self.beam += dt * w as f32 / 2.5 * model.tempo.sqrt();
        let to = self.beam as usize;
        for x in from..to {
            let x = x % w;
            if x == 0 {
                self.last = None;
            }
            let y = self.row(model, x);
            let prev = self.last.unwrap_or(y);
            let (a, b) = (prev.min(y), prev.max(y));
            for r in a..=b {
                let ch = if a == b {
                    '-'
                } else if r == y {
                    if y < prev {
                        '/'
                    } else {
                        '\\'
                    }
                } else {
                    '|'
                };
                self.phosphor.put(x, r, ch, hue, 1.0);
            }
            self.last = Some(y);
        }
        self.beam %= w as f32;
    }

    fn draw(&self, model: &Model, out: &mut Canvas) {
        let (w, h) = (self.phosphor.w, self.phosphor.h);
        for y in 0..h {
            for x in 0..w {
                let grid_x = x % 10 == 0;
                let grid_y = y % 4 == 0;
                if grid_x && grid_y {
                    out.put(x, y, '+', INK, 0.35);
                } else if grid_y && x % 2 == 0 {
                    out.put(x, y, '.', INK, 0.22);
                } else if grid_x {
                    out.put(x, y, ':', INK, 0.18);
                }
            }
        }
        out.overlay(&self.phosphor);
        if model.wave.is_empty() {
            out.text(
                2,
                h / 2,
                "no wave: nothing the answers carried was a series",
                INK,
                0.8,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_interpolates_and_wraps() {
        let wave = [0.0, 10.0];
        assert_eq!(sample(&wave, 0.5), 5.0);
        assert_eq!(sample(&wave, 2.0), 0.0);
        assert_eq!(sample(&wave, 1.5), 5.0);
        assert_eq!(sample(&[], 3.0), 0.0);
    }
}
