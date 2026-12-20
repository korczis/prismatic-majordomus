//! One still frame: a scene run for a few seconds of its own time over a model, framed, and
//! written as text and as coloured runs. The terminal's `--once`, the `saver.frame`
//! capability and the `/ui/saver` screen all draw through here, so a frame is one thing
//! whichever surface asks for it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::canvas::Canvas;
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

/// The canvas as coloured runs, row by row.
pub(crate) fn runs(canvas: &Canvas) -> Vec<Vec<Run>> {
    (0..canvas.h)
        .map(|y| {
            let mut row: Vec<Run> = Vec::new();
            for x in 0..canvas.w {
                let c = canvas.get(x, y);
                let (ch, colour) = if c.lit() {
                    let rgb = c.colour();
                    (c.ch, format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2))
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
