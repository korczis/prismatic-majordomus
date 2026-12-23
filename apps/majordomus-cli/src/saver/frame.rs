//! One still frame: a scene run for a few seconds of its own time over a model, framed, and
//! written as text and as coloured runs. The terminal's `--once`, the `saver.frame`
//! capability and the `/ui/saver` screen all draw through here, so a frame is one thing
//! whichever surface asks for it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::canvas::{designed, Canvas, Rgb};
use super::hud::{self, Frame};
use super::model::Model;
use super::scene::{Director, Set};

/// The smallest and largest frame drawn, in cells.
pub(crate) const WIDTH: (usize, usize) = (40, 320);
/// The smallest and largest frame drawn, in rows.
pub(crate) const HEIGHT: (usize, usize) = (12, 120);

/// A run of cells of one colour on a row: how a frame travels without a cell per object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverRun")]
pub struct Run {
    /// The glyphs.
    pub text: String,
    /// Their colour, `#rrggbb`; empty for blank cells.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
}

/// A drawn frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "SaverStill")]
pub struct Still {
    /// The scene drawn.
    pub scene: String,
    /// What its marks are.
    pub caption: String,
    /// Columns.
    pub width: usize,
    /// Rows.
    pub height: usize,
    /// The rows as plain text, trailing blanks trimmed.
    pub text: String,
    /// The rows as coloured runs.
    pub rows: Vec<Vec<Run>>,
}

/// Draw `scene` (the first when none is named) over `model` at `width` × `height`, at `seconds`
/// of its time, placed by `seed`. The size is kept within [`WIDTH`] and [`HEIGHT`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn still(
    scenes: &Set,
    model: &Model,
    scene: Option<&str>,
    width: usize,
    height: usize,
    seed: u64,
    seconds: f32,
    now: f64,
) -> Result<Still, String> {
    let w = width.clamp(WIDTH.0, WIDTH.1);
    let h = height.clamp(HEIGHT.0, HEIGHT.1);
    let mut director = Director::new(scenes, scene, 0.0, (w, h - hud::ROWS), seed)?;
    director.model(model);
    director.step(seconds.clamp(0.0, 20.0));
    let drawn = director.draw();
    let (name, caption, index, count) = director.showing();
    let name = name.to_string();
    let canvas = hud::compose(
        w,
        h,
        &drawn,
        model,
        &Frame {
            scene: &name,
            index: (index, count),
            caption: caption.clone(),
            now,
            scroll: now,
            panel: false,
            paused: false,
            keys: "",
        },
    );
    Ok(Still {
        scene: name,
        caption,
        width: w,
        height: h,
        text: canvas.plain(),
        rows: runs(&canvas),
    })
}

/// The contrast a lit letter keeps against the ground: WCAG's 4.5:1 for text (AA).
const LEGIBLE: f64 = 4.5;

/// The ground every frame is drawn on: the design's sunken ground in the dark theme, which is
/// the stage of the web screen (`ui/saver.rs`) and next to the black of a terminal.
fn ground() -> Rgb {
    static GROUND: std::sync::OnceLock<Rgb> = std::sync::OnceLock::new();
    *GROUND.get_or_init(|| designed(|d| d.resolve("sunken", true).map(|r| r.literal)))
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// `rgb` when it reads at [`LEGIBLE`] on `ground`, else the first colour toward white, in
/// twentieths, that does. A cell's colour is its hue scaled by its luminance toward black, so
/// a dim cell is darker than its ground allows a letter to be; on 2026-12-23 the UI audit
/// measured three such runs on `/ui/saver` below 4.5:1. The dimmest letter stays the dimmest
/// one that can still be read, and a colour that reads is left as it is.
pub(crate) fn legible(rgb: Rgb, ground: Rgb) -> Rgb {
    let on = hex(ground);
    let reads = |c: Rgb| crate::design::contrast::ratio(&hex(c), &on).is_some_and(|r| r >= LEGIBLE);
    (0..=20u8)
        .map(|step| rgb.mix(Rgb::white(), f32::from(step) / 20.0))
        .find(|c| reads(*c))
        .unwrap_or_else(Rgb::white)
}

/// The canvas as coloured runs, row by row, each lit run legible on the ground.
pub(crate) fn runs(canvas: &Canvas) -> Vec<Vec<Run>> {
    let ground = ground();
    // a run is one colour, so the colour before is the one most often asked again
    let mut last: Option<(Rgb, Rgb)> = None;
    let mut lift = |rgb: Rgb| match last {
        Some((from, to)) if from == rgb => to,
        _ => {
            let to = legible(rgb, ground);
            last = Some((rgb, to));
            to
        }
    };
    (0..canvas.h)
        .map(|y| {
            let mut row: Vec<Run> = Vec::new();
            for x in 0..canvas.w {
                let c = canvas.get(x, y);
                let (ch, colour) = if c.lit() {
                    (c.ch, hex(lift(c.colour())))
                } else {
                    (' ', String::new())
                };
                match row.last_mut() {
                    Some(run) if run.colour == colour => run.text.push(ch),
                    _ => row.push(Run {
                        text: ch.to_string(),
                        colour,
                    }),
                }
            }
            if row.last().is_some_and(|r| r.colour.is_empty()) {
                row.pop();
            }
            row
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saver::model::{Strand, Verdict};

    /// A letter drawn dim is lifted until it reads at 4.5:1 on the stage's ground, and one
    /// that already reads keeps its colour; every lit run of a frame of dim cells reads.
    #[test]
    fn every_lit_letter_reads_on_the_ground_and_a_legible_one_is_left_alone() {
        let ground = ground();
        let ratio = |c: Rgb| crate::design::contrast::ratio(&hex(c), &hex(ground)).unwrap();
        assert!(
            ratio(Rgb::white()) >= LEGIBLE,
            "the design's white reads on its ground"
        );
        let dim = Verdict::Ok.colour().at(0.15);
        assert!(
            ratio(dim) < LEGIBLE,
            "a dim cell is darker than a letter may be"
        );
        let lifted = legible(dim, ground);
        assert!(ratio(lifted) >= LEGIBLE);
        assert_eq!(legible(Rgb::white(), ground), Rgb::white());
        assert_eq!(legible(lifted, ground), lifted, "a legible colour is kept");

        let mut canvas = Canvas::new(6, 2);
        canvas.text(0, 0, "dim", Verdict::Ok.colour(), 0.15);
        canvas.text(0, 1, "lit", Verdict::Fail.colour(), 1.0);
        canvas.text(3, 1, "low", Verdict::Fail.colour(), 0.1);
        let lit: Vec<Run> = runs(&canvas)
            .into_iter()
            .flatten()
            .filter(|r| !r.colour.is_empty())
            .collect();
        assert!(lit.len() >= 2, "{lit:?}");
        for run in &lit {
            let r = crate::design::contrast::ratio(&run.colour, &hex(ground)).unwrap();
            assert!(r >= LEGIBLE, "{run:?} reads at {r}");
        }
    }

    #[test]
    fn a_still_is_bounded_reproducible_and_its_runs_spell_its_text() {
        let model = Model {
            strands: vec![Strand {
                text: "Blocked issues: 524".into(),
                verdict: Verdict::Warn,
                weight: 1.0,
                origin: String::new(),
            }],
            ..Model::default()
        };
        let all = crate::saver::scene::configured(&crate::saver::testing::scenes(), &[]).unwrap();
        let still = |scene: &str, w, h| still(&all, &model, Some(scene), w, h, 7, 4.0, 0.0);
        let a = still("rain", 10, 1000).unwrap();
        assert_eq!((a.width, a.height), (WIDTH.0, HEIGHT.1));
        assert_eq!(a, still("rain", 10, 1000).unwrap());
        assert!(still("nope", 80, 24).is_err());
        for (row, line) in a.rows.iter().zip(a.text.lines()) {
            let spelled: String = row.iter().map(|r| r.text.as_str()).collect();
            assert_eq!(spelled.trim_end(), line);
        }
        assert!(a
            .rows
            .iter()
            .flatten()
            .all(|r| r.colour.is_empty() || r.colour.len() == 7));
    }
}
