//! Scenes: the ways one model is drawn, and the director that cycles and cross-fades them.
//!
//! A scene is a small state machine over a [`Canvas`]: it is told when the model changes,
//! advanced by the time that passed, and asked to draw. It draws marks from the model only;
//! its randomness places them. Adding a scene is one file here and one entry in [`all`].

use super::canvas::Canvas;
use super::model::Model;
use super::rng::Rng;

mod plasma;
mod rain;
mod scope;
mod spectrum;

/// One way of drawing the model.
pub(crate) trait Scene {
    /// The scene's name, as `--scene` takes it.
    fn name(&self) -> &'static str;
    /// One line saying what the marks are, drawn under the header: a reader can always tell
    /// what is data and what is decoration.
    fn caption(&self, model: &Model) -> String;
    /// The area changed.
    fn resize(&mut self, w: usize, h: usize);
    /// The derivation answered anew.
    fn model(&mut self, model: &Model, rng: &mut Rng);
    /// `dt` seconds passed.
    fn step(&mut self, model: &Model, dt: f32, rng: &mut Rng);
    /// Draw onto a dark canvas of the scene's size.
    fn draw(&self, model: &Model, out: &mut Canvas);
}

/// Every scene, in the order the director cycles them.
pub(crate) fn all() -> Vec<Box<dyn Scene>> {
    vec![
        Box::new(rain::Rain::default()),
        Box::new(spectrum::Spectrum::default()),
        Box::new(scope::Scope::default()),
        Box::new(plasma::Plasma::default()),
    ]
}

/// The names, for `--scene` and the help.
pub(crate) fn names() -> Vec<&'static str> {
    all().iter().map(|s| s.name()).collect()
}

/// How long a cross-fade takes, in seconds.
const FADE: f32 = 2.5;

/// Cycles the scenes, cross-fading from one to the next.
pub(crate) struct Director {
    scenes: Vec<Box<dyn Scene>>,
    current: usize,
    /// The scene fading in, and how far, in `[0, 1]`.
    next: Option<(usize, f32)>,
    /// Seconds in the current scene.
    held: f32,
    /// Seconds a scene is held before the next fades in; `0` holds one scene.
    pub(crate) cycle: f32,
    w: usize,
    h: usize,
}

impl Director {
    /// A director over every scene, starting at the named one (the first when unknown).
    pub(crate) fn new(start: &str, cycle: f32, w: usize, h: usize) -> Self {
        let mut scenes = all();
        for s in &mut scenes {
            s.resize(w, h);
        }
        let current = scenes.iter().position(|s| s.name() == start).unwrap_or(0);
        Director {
            scenes,
            current,
            next: None,
            held: 0.0,
            cycle,
            w,
            h,
        }
    }

    /// The scene being shown (the incoming one once it is more than half in), its position
    /// and how many there are.
    pub(crate) fn showing(&self) -> (&dyn Scene, usize, usize) {
        let i = match self.next {
            Some((n, t)) if t >= 0.5 => n,
            _ => self.current,
        };
        (self.scenes[i].as_ref(), i, self.scenes.len())
    }

    /// Resize every scene.
    pub(crate) fn resize(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        for s in &mut self.scenes {
            s.resize(w, h);
        }
    }

    /// Tell every scene the model changed.
    pub(crate) fn model(&mut self, model: &Model, rng: &mut Rng) {
        for s in &mut self.scenes {
            s.model(model, rng);
        }
    }

    /// Fade to the scene `by` steps away (`1` the next, `-1` the previous).
    pub(crate) fn turn(&mut self, by: isize) {
        let n = self.scenes.len() as isize;
        let to = (self.current as isize + by).rem_euclid(n) as usize;
        self.go(to);
    }

    /// Fade to the scene at `index`, if there is one.
    pub(crate) fn go(&mut self, index: usize) {
        if index < self.scenes.len() && index != self.current {
            self.next = Some((index, 0.0));
            self.held = 0.0;
        }
    }

    /// Advance the shown scenes by `dt` seconds, and the cycle.
    pub(crate) fn step(&mut self, model: &Model, dt: f32, rng: &mut Rng) {
        self.scenes[self.current].step(model, dt, rng);
        match self.next {
            Some((n, t)) => {
                self.scenes[n].step(model, dt, rng);
                let t = t + dt / FADE;
                if t >= 1.0 {
                    self.current = n;
                    self.next = None;
                    self.held = 0.0;
                } else {
                    self.next = Some((n, t));
                }
            }
            None => {
                self.held += dt;
                if self.cycle > 0.0 && self.held >= self.cycle {
                    self.turn(1);
                }
            }
        }
    }

    /// The frame: the current scene, cross-faded into the next while one comes in.
    pub(crate) fn draw(&self, model: &Model) -> Canvas {
        let mut a = Canvas::new(self.w, self.h);
        self.scenes[self.current].draw(model, &mut a);
        match self.next {
            Some((n, t)) => {
                let mut b = Canvas::new(self.w, self.h);
                self.scenes[n].draw(model, &mut b);
                Canvas::blend(&a, &b, t)
            }
            None => a,
        }
    }
}

/// The glyph ramp, from faint to dense: the ASCII the plasma and the scope shade with.
pub(crate) const RAMP: &[char] = &[' ', '.', ',', ':', ';', '-', '=', '+', '*', '#', '%', '@'];

/// The glyph of a density in `[0, 1]`.
pub(crate) fn ramp(v: f32) -> char {
    let i = (v.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32).round() as usize;
    RAMP[i]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saver::model::{Band, Strand, Verdict};

    fn sample() -> Model {
        Model {
            mood: Verdict::Warn,
            tempo: 1.5,
            strands: vec![
                Strand {
                    text: "Blocked issues: 524".into(),
                    verdict: Verdict::Warn,
                    weight: 2.0,
                    origin: "dashboard.overview/questions/2/cards/0".into(),
                },
                Strand {
                    text: "Health: unknown".into(),
                    verdict: Verdict::Unknown,
                    weight: 1.0,
                    origin: "dashboard.overview/questions/0/cards/0".into(),
                },
            ],
            bands: vec![
                Band {
                    label: "Blocked issues".into(),
                    value: 524.0,
                    verdict: Verdict::Warn,
                },
                Band {
                    label: "merged".into(),
                    value: 7.0,
                    verdict: Verdict::Signal,
                },
            ],
            wave: vec![0.0, 1.0, 3.0, 2.0, 0.0, 5.0],
            wave_label: "test".into(),
            ..Model::default()
        }
    }

    /// Run every scene a while over the sample and hand back what it drew.
    fn frames() -> Vec<(&'static str, Canvas)> {
        let model = sample();
        let mut rng = Rng::new(7);
        all()
            .into_iter()
            .map(|mut s| {
                s.resize(60, 20);
                s.model(&model, &mut rng);
                for _ in 0..90 {
                    s.step(&model, 1.0 / 30.0, &mut rng);
                }
                let mut c = Canvas::new(60, 20);
                s.draw(&model, &mut c);
                (s.name(), c)
            })
            .collect()
    }

    #[test]
    fn every_scene_draws_something_and_only_in_the_models_colours() {
        let allowed: Vec<_> = Verdict::ALL.iter().map(|v| v.rgb()).collect();
        for (name, canvas) in frames() {
            let lit: Vec<_> = canvas.lit_cells().collect();
            assert!(!lit.is_empty(), "{name} drew nothing");
            for (x, y, c) in lit {
                assert!(
                    allowed.contains(&c.hue) || c.hue == super::super::hud::INK,
                    "{name} painted ({x},{y}) a hue no verdict has: {:?}",
                    c.hue
                );
            }
        }
    }

    #[test]
    fn no_scene_paints_green_when_nothing_is_ok() {
        let ok = Verdict::Ok.rgb();
        for (name, canvas) in frames() {
            assert!(
                canvas.lit_cells().all(|(_, _, c)| c.hue != ok),
                "{name} painted green while no source said ok"
            );
        }
    }

    #[test]
    fn the_rain_spells_the_strands() {
        let (_, rain) = frames().into_iter().find(|(n, _)| *n == "rain").unwrap();
        let letters: String = "Blocked issues: 524Health: unknown".chars().collect();
        assert!(rain.lit_cells().all(|(_, _, c)| letters.contains(c.ch)));
    }

    #[test]
    fn the_director_cycles_and_cross_fades() {
        let model = sample();
        let mut rng = Rng::new(1);
        let mut d = Director::new("spectrum", 1.0, 40, 10);
        assert_eq!(d.showing().0.name(), "spectrum");
        for _ in 0..30 {
            d.step(&model, 0.05, &mut rng);
        }
        assert!(d.next.is_some(), "a held scene gives way after its cycle");
        d.cycle = 0.0;
        for _ in 0..100 {
            d.step(&model, 0.05, &mut rng);
        }
        assert_eq!(d.showing().0.name(), "scope");
        d.turn(-2);
        assert_eq!(d.next.map(|(n, _)| n), Some(0));
        let _ = d.draw(&model);
        assert_eq!(names(), ["rain", "spectrum", "scope", "plasma"]);
    }
}
